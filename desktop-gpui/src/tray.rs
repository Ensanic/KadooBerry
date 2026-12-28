//! Native tray hosts. Callbacks enqueue bounded messages and leave backend work to the shell.
use std::io::Cursor;

use gpui::Window;
use kadooberry::{Client, NativeTrayAction, NativeTrayState};
use tokio::sync::mpsc::Sender;

use crate::{appearance_preferences::AppearancePreferences, design::Locale};

pub enum Event {
    Open,
    Quit,
    Run(NativeTrayAction),
    #[cfg(target_os = "linux")]
    Availability(bool),
}

#[derive(Clone, PartialEq, Eq)]
pub struct Model {
    pub state: NativeTrayState,
    locale: Locale,
    brand: Locale,
}

impl Model {
    pub fn new(state: NativeTrayState, visual: AppearancePreferences, locale: Locale) -> Self {
        Self {
            state,
            locale,
            brand: visual.palette(true).logo_locale.unwrap_or(locale),
        }
    }

    fn text(&self, name: &str) -> String {
        self.locale.text(name).to_string()
    }
}

const ACTIONS: [(&str, &str); 5] = [
    ("show", "Open KadooBerry"),
    ("connect", "Connect / Resume"),
    ("pause", "Pause"),
    ("disconnect", "Disconnect"),
    ("quit", "Quit KadooBerry"),
];

fn action(id: &str) -> Option<Event> {
    Some(match id {
        "show" => Event::Open,
        "quit" => Event::Quit,
        "connect" => Event::Run(NativeTrayAction::Connect),
        "pause" => Event::Run(NativeTrayAction::Pause),
        "disconnect" => Event::Run(NativeTrayAction::Disconnect),
        _ => Event::Run(NativeTrayAction::Select(
            id.strip_prefix("choose-")?.to_owned(),
        )),
    })
}

fn icon(brand: Locale) -> Result<(u32, u32, Vec<u8>), String> {
    let source: &[u8] = if brand.rtl() {
        include_bytes!("../../windows/icons/icon-fa.png")
    } else {
        include_bytes!("../../windows/icons/icon.png")
    };
    let mut reader = png::Decoder::new(Cursor::new(source))
        .read_info()
        .map_err(|e| e.to_string())?;
    let mut bytes = vec![0; reader.output_buffer_size().ok_or("Invalid tray icon.")?];
    let frame = reader.next_frame(&mut bytes).map_err(|e| e.to_string())?;
    if frame.color_type != png::ColorType::Rgba || frame.bit_depth != png::BitDepth::Eight {
        return Err("Invalid tray icon.".into());
    }
    bytes.truncate(frame.buffer_size());
    Ok((frame.width, frame.height, bytes))
}

#[cfg(target_os = "linux")]
pub struct Host(ksni::Handle<LinuxTray>);

#[cfg(target_os = "linux")]
impl Host {
    pub async fn start(_: &Client, model: Model, events: Sender<Event>) -> Result<Self, String> {
        use ksni::TrayMethods;
        let item = LinuxTray {
            icon: linux_icon(model.brand)?,
            model,
            events,
        };
        item.spawn().await.map(Self).map_err(|e| e.to_string())
    }

    pub async fn update(&self, model: Model) -> Result<(), String> {
        self.0
            .update(move |item| {
                if item.model.brand != model.brand {
                    item.icon = linux_icon(model.brand)?;
                }
                item.model = model;
                Ok(())
            })
            .await
            .ok_or("The desktop tray service closed.")?
    }
}

#[cfg(target_os = "linux")]
impl Drop for Host {
    fn drop(&mut self) {
        // Sending the shutdown command is synchronous. The service runs on the app runtime.
        drop(self.0.shutdown());
    }
}

#[cfg(target_os = "linux")]
struct LinuxTray {
    model: Model,
    events: Sender<Event>,
    icon: ksni::Icon,
}

#[cfg(target_os = "linux")]
fn linux_icon(brand: Locale) -> Result<ksni::Icon, String> {
    let (width, height, mut bytes) = icon(brand)?;
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.rotate_right(1); // The StatusNotifier pixmap is network-order ARGB.
    }
    Ok(ksni::Icon {
        width: width as i32,
        height: height as i32,
        data: bytes,
    })
}

#[cfg(target_os = "linux")]
impl ksni::Tray for LinuxTray {
    fn id(&self) -> String {
        "ir.kasra.kasrang.gpui".into()
    }

    fn title(&self) -> String {
        self.model.text("KadooBerry")
    }

    fn activate(&mut self, _: i32, _: i32) {
        let _ = self.events.try_send(Event::Open);
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }

    fn text_direction(&self) -> ksni::TextDirection {
        if self.model.locale.rtl() {
            ksni::TextDirection::RightToLeft
        } else {
            ksni::TextDirection::LeftToRight
        }
    }

    fn watcher_online(&self) {
        let _ = self.events.try_send(Event::Availability(true));
    }

    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        let _ = self.events.try_send(Event::Availability(false));
        true
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::{StandardItem, SubMenu};
        let item = |id: String, label: String| {
            StandardItem {
                label: label.replace('_', "__"),
                activate: Box::new(move |tray: &mut Self| {
                    if let Some(event) = action(&id) {
                        let _ = tray.events.try_send(event);
                    }
                }),
                ..Default::default()
            }
            .into()
        };
        let mut menu = Vec::with_capacity(ACTIONS.len() + 1);
        for (index, (id, label)) in ACTIONS.into_iter().enumerate() {
            if index == 1 {
                menu.push(
                    SubMenu {
                        label: self.model.text("Servers"),
                        enabled: !self.model.state.servers.is_empty(),
                        submenu: self
                            .model
                            .state
                            .servers
                            .iter()
                            .map(|(id, name)| item(format!("choose-{id}"), name.clone()))
                            .collect(),
                        ..Default::default()
                    }
                    .into(),
                );
            }
            menu.push(item(id.into(), self.model.text(label)));
        }
        menu
    }
}

#[cfg(windows)]
pub struct Host {
    tray: tray_icon::TrayIcon,
    brand: std::cell::Cell<Locale>,
}

#[cfg(windows)]
impl Host {
    pub async fn start(_: &Client, model: Model, events: Sender<Event>) -> Result<Self, String> {
        use tray_icon::{
            MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent, menu::MenuEvent,
        };
        let tray = TrayIconBuilder::new()
            .with_tooltip(model.text("KadooBerry"))
            .with_icon(windows_icon(model.brand)?)
            .with_menu(Box::new(windows_menu(&model)?))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string())?;
        let menu_events = events.clone();
        let _ = MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            if let Some(event) = action(event.id().as_ref()) {
                let _ = menu_events.try_send(event);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = events.try_send(Event::Open);
            }
        }));
        Ok(Self {
            tray,
            brand: std::cell::Cell::new(model.brand),
        })
    }

    pub async fn update(&self, model: Model) -> Result<(), String> {
        if self.brand.get() != model.brand {
            self.tray
                .set_icon(Some(windows_icon(model.brand)?))
                .map_err(|e| e.to_string())?;
            self.brand.set(model.brand);
        }
        self.tray.set_menu(Some(Box::new(windows_menu(&model)?)));
        self.tray
            .set_tooltip(Some(model.text("KadooBerry")))
            .map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
fn windows_icon(brand: Locale) -> Result<tray_icon::Icon, String> {
    let (width, height, bytes) = icon(brand)?;
    tray_icon::Icon::from_rgba(bytes, width, height).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn windows_menu(model: &Model) -> Result<tray_icon::menu::Menu, String> {
    use tray_icon::menu::{Menu, MenuItem, Submenu};
    let menu = Menu::new();
    for (index, (id, label)) in ACTIONS.into_iter().enumerate() {
        if index == 1 {
            let servers = Submenu::new(model.text("Servers"), !model.state.servers.is_empty());
            for (id, name) in &model.state.servers {
                servers
                    .append(&MenuItem::with_id(
                        format!("choose-{id}"),
                        name.replace('&', "&&"),
                        true,
                        None,
                    ))
                    .map_err(|e| e.to_string())?;
            }
            menu.append(&servers).map_err(|e| e.to_string())?;
        }
        menu.append(&MenuItem::with_id(id, model.text(label), true, None))
            .map_err(|e| e.to_string())?;
    }
    Ok(menu)
}

pub fn hide(window: &Window) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd(window) {
        // SAFETY: The live main window belongs to the calling GPUI thread.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE,
            );
        }
        return;
    }
    window.minimize_window();
}

pub fn open(window: &Window) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd(window) {
        // SAFETY: The live main window belongs to the calling GPUI thread.
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            ShowWindow(
                hwnd,
                if IsIconic(hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
        }
    }
    window.activate_window();
}

#[cfg(windows)]
fn hwnd(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    Some(handle.hwnd.get() as _)
}
