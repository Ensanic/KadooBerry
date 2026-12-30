//! Native equivalents of the original desktop controls and visual tokens.
mod flag_png;
mod icon_paths;
pub mod input;

use gpui::{prelude::*, *};
use std::{borrow::Cow, collections::HashMap, sync::LazyLock};

pub const CONTROL: f32 = 10.;
pub const CARD: f32 = 16.;
pub const HERO: f32 = 22.;
pub const GAP: f32 = 12.;
pub const LARGE_GAP: f32 = 24.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    English,
    Persian,
}

impl Locale {
    pub fn rtl(self) -> bool {
        self == Self::Persian
    }

    pub fn text(self, english: &str) -> SharedString {
        static FA: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
            serde_json::from_str(include_str!("../../../windows/web/i18n/fa.json"))
                .expect("checked-in Persian dictionary must be valid JSON")
        });
        if self.rtl() {
            if let Some(value) = FA.get(english) {
                return SharedString::new(value);
            }
            let native = match english {
                "Preview updates" => "به‌روزرسانی‌های پیش‌نمایش",
                "The authenticated GPUI draft feed is unavailable." => {
                    "فهرست احراز هویت‌شدهٔ پیش‌نویس‌های GPUI در دسترس نیست."
                }
                "Current version" => "نسخهٔ فعلی",
                "Latest version" => "آخرین نسخه",
                "You’re up to date" => "نسخهٔ شما به‌روز است",
                "Download update" => "دانلود به‌روزرسانی",
                "Verifying…" => "در حال اعتبارسنجی…",
                "The verified preview package is ready." => "بستهٔ تأییدشدهٔ پیش‌نمایش آماده است.",
                "Copy path" => "کپی مسیر",
                _ => english,
            };
            return SharedString::new(native);
        }
        SharedString::new(english)
    }

    pub fn typography<S: Styled>(self, style: S, size: f32, leading: f32, weight: FontWeight) -> S {
        style
            .font_family(if self.rtl() { "Dastkhat" } else { "Inter" })
            .text_size(gpui::rems((size) / 16.))
            .line_height(gpui::rems((size * leading) / 16.))
            .font_weight(weight)
            .text_align(if self.rtl() {
                TextAlign::Right
            } else {
                TextAlign::Left
            })
    }

    pub fn body(self, style: Div) -> Div {
        style
            .font_family(if self.rtl() { "Dastkhat" } else { "Inter" })
            .text_size(gpui::rems((15.) / 16.))
            .line_height(gpui::rems((if self.rtl() { 24.75 } else { 22.5 }) / 16.))
            .text_align(if self.rtl() {
                TextAlign::Right
            } else {
                TextAlign::Left
            })
    }

    pub fn row(self) -> Div {
        let row = div().flex().items_center().gap(px(GAP));
        if self.rtl() {
            row.flex_row_reverse()
        } else {
            row.flex_row()
        }
    }

    pub fn title(self, key: &str, size: f32) -> impl IntoElement {
        div()
            .text_size(gpui::rems((size) / 16.))
            .line_height(gpui::rems(
                (size * if self.rtl() { 1.45 } else { 1.2 }) / 16.,
            ))
            .font_weight(FontWeight::BOLD)
            .child(self.text(key))
    }
}

pub fn register_fonts(text: &TextSystem) -> gpui::Result<()> {
    macro_rules! fonts {
        ($($file:literal),+) => { vec![$(Cow::Borrowed(&include_bytes!(concat!("../../../app/src/main/res/font/", $file))[..])),+] };
    }
    text.add_fonts(fonts![
        "inter_regular.ttf",
        "inter_medium.ttf",
        "inter_semibold.ttf",
        "inter_bold.ttf",
        "jetbrains_mono.ttf",
        "dastkhat_regular.ttf",
        "dastkhat_medium.ttf",
        "dastkhat_semibold.ttf",
        "dastkhat_bold.ttf"
    ])
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: u32,
    pub surface: u32,
    pub surface2: u32,
    pub text: u32,
    pub muted: u32,
    pub line: u32,
    pub line_strong: u32,
    pub primary: u32,
    pub on_primary: u32,
    pub tonal: u32,
    pub track: u32,
    pub hover: u32,
    pub danger: u32,
    pub on_danger: u32,
    pub good: u32,
    pub warn: u32,
    pub raised: u32,
    pub logo_locale: Option<Locale>,
    pub simple: bool,
    pub reduce_motion: bool,
    pub contrast: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Berry,
    Ocean,
    Pine,
    Rose,
    Custom,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: 0x0e0e13,
                surface: 0x17171f,
                surface2: 0x20202a,
                text: 0xeef0ff,
                muted: 0xa6aac6,
                line: 0x2b2b37,
                line_strong: 0x31364f,
                primary: 0xb69bff,
                on_primary: 0x17143f,
                tonal: 0x342550,
                track: 0x20202a,
                hover: 0x1d2137,
                danger: 0xff9eaa,
                on_danger: 0x3a0912,
                good: 0x5fe0bf,
                warn: 0xffc46b,
                raised: 0x353445,
                logo_locale: None,
                simple: false,
                reduce_motion: false,
                contrast: false,
            }
        } else {
            Self {
                dark,
                bg: 0xf3f4fa,
                surface: 0xffffff,
                surface2: 0xf7f8fc,
                text: 0x13152e,
                muted: 0x5c6080,
                line: 0xe4e6f0,
                line_strong: 0xd4d7e5,
                primary: 0x7040cf,
                on_primary: 0xffffff,
                tonal: 0xefe8ff,
                track: 0xe9ebf4,
                hover: 0xeef0f8,
                danger: 0xc22f4f,
                on_danger: 0xffffff,
                good: 0x0a8a6c,
                warn: 0xb06a00,
                raised: 0xffffff,
                logo_locale: None,
                simple: false,
                reduce_motion: false,
                contrast: false,
            }
        }
    }

    pub fn accent(self, accent: Accent) -> Self {
        let (light, dark) = match accent {
            Accent::Berry | Accent::Custom => (0x7040cf, 0xb69bff),
            Accent::Ocean => (0x0066a4, 0x8acaff),
            Accent::Pine => (0x006e59, 0x77dfbe),
            Accent::Rose => (0xa92764, 0xff9ece),
        };
        self.with_primary(if self.dark { dark } else { light })
    }

    pub fn with_primary(mut self, primary: u32) -> Self {
        self.primary = primary;
        // workspace.js recomputes tonal in sRGB when applying appearance preferences.
        let amount = if self.dark { 18 } else { 11 };
        self.tonal = [16, 8, 0].into_iter().fold(0u32, |color, shift| {
            let channel = (((self.primary >> shift) & 255) * amount
                + ((self.surface >> shift) & 255) * (100 - amount)
                + 50)
                / 100;
            color | channel << shift
        });
        self
    }

    pub fn elevation(self, overlay: bool) -> Vec<BoxShadow> {
        if overlay && self.dark {
            vec![
                shadow(40., 100., -20., 0x000000ee),
                shadow(0., 0., 1., 0xffffff0d),
            ]
        } else if overlay {
            vec![
                shadow(40., 90., -24., 0x10123a66),
                shadow(2., 6., 0., 0x10123a14),
            ]
        } else if self.dark {
            vec![
                shadow(1., 2., 0., 0x00000055),
                shadow(14., 30., -16., 0x000000cc),
            ]
        } else {
            vec![
                shadow(1., 2., 0., 0x1316300d),
                shadow(12., 30., -16., 0x13163033),
            ]
        }
    }
}

fn shadow(y: f32, blur: f32, spread: f32, color: u32) -> BoxShadow {
    BoxShadow::new(px(0.), px(y), rgba(color).into())
        .blur_radius(px(blur))
        .spread_radius(px(spread))
}

pub struct DesktopAssets;

include!(concat!(env!("OUT_DIR"), "/flags.rs"));

pub fn flag(code: &str) -> Img {
    let flag = if code == "IR" {
        img("flags/IR.svg")
    } else {
        let path = SharedString::from(format!("flags/{code}.png"));
        img(move |window: &mut Window, cx: &mut App| {
            window.use_asset::<gpui::AssetLogger<flag_png::FlagPng>>(&path, cx)
        })
    };
    flag.w(px(24.)).h(px(17.)).flex_none()
}

impl AssetSource for DesktopAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let retained: Option<&[u8]> = match path {
            "mark-fill.svg" => Some(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect x="2" y="2" width="60" height="60" rx="14" fill="black"/></svg>"#),
            "mark-latin.svg" => Some(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path d="M21 15V49 M25 36L42 15" fill="none" stroke="black" stroke-width="7"/></svg>"#),
            "mark-persian.svg" => Some(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path d="M14 32V40 Q14 47 21 47H41 Q52 47 45 40 M30 30V25L51 13" fill="none" stroke="black" stroke-width="7"/></svg>"#),
            "mark-accent.svg" => Some(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path d="M32 33L43 49" stroke="black" stroke-width="7"/></svg>"#),
            "mark-accent-fa.svg" => Some(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path d="M35 30L45 40" stroke="black" stroke-width="7"/></svg>"#),
            "ensanic.svg" => Some(include_bytes!("../../../windows/web/ensanic.svg").as_slice()),

            _ => flag_asset(path),
        };
        if let Some(bytes) = retained {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        let Some(name) = path
            .strip_prefix("icons/")
            .and_then(|key| key.strip_suffix(".svg"))
        else {
            return Ok(None);
        };
        let (name, mirror) = name
            .strip_suffix("-rtl")
            .map_or((name, false), |name| (name, true));
        let mut svg = String::from(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round">"#,
        );
        if mirror {
            svg.push_str(r#"<g transform="translate(24 0) scale(-1 1)">"#);
        }
        if name == "select-chevron" {
            svg.push_str(r#"<path stroke-width="2.2" d="m7 10 5 5 5-5"/>"#);
        } else {
            let Some((_, paths)) = icon_paths::PATHS.iter().find(|(key, _)| *key == name) else {
                return Ok(None);
            };
            for path in *paths {
                let (class, geometry) = path.split_once('@').unwrap_or(("", path));
                svg.push_str(&format!(r#"<path class="{class}" d="{geometry}"/>"#));
            }
        }
        if mirror {
            svg.push_str("</g>");
        }
        svg.push_str("</svg>");
        Ok(Some(Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(if path == "icons" {
            icon_paths::PATHS
                .iter()
                .map(|(name, _)| format!("icons/{name}.svg").into())
                .collect()
        } else {
            Vec::new()
        })
    }
}

pub fn icon(name: &str, locale: Locale, size: f32, color: u32) -> Svg {
    let suffix = if locale.rtl() && matches!(name, "arrow" | "route" | "log") {
        "-rtl"
    } else {
        ""
    };
    svg()
        .path(format!("icons/{name}{suffix}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(rgb(color))
}

pub fn brand_mark(locale: Locale) -> Div {
    let layer = |path: &'static str, color| {
        svg()
            .absolute()
            .inset_0()
            .path(path)
            .size(px(34.))
            .text_color(rgb(color))
    };
    div()
        .relative()
        .size(px(34.))
        .flex_none()
        .child(layer("mark-fill.svg", 0x10101b))
        .child(layer(
            if locale.rtl() {
                "mark-persian.svg"
            } else {
                "mark-latin.svg"
            },
            0xfaf9ff,
        ))
        .child(layer(
            if locale.rtl() {
                "mark-accent-fa.svg"
            } else {
                "mark-accent.svg"
            },
            0xac88ff,
        ))
}

pub fn brand(locale: Locale, palette: Palette) -> Div {
    locale
        .row()
        .gap(px(9.))
        .text_color(rgb(palette.text))
        .font_weight(FontWeight::BOLD)
        .child(brand_mark(palette.logo_locale.unwrap_or(locale)))
        .child(locale.text("KadooBerry"))
}

#[derive(Clone, Copy)]
pub enum Button {
    Primary,
    Secondary,
    Plain,
    Danger,
    Tab,
    Select,
    Nav,
    Sidebar,
}

pub fn button(
    id: &'static str,
    label: SharedString,
    palette: Palette,
    variant: Button,
    focus: &FocusHandle,
    selected: bool,
    disabled: bool,
) -> Stateful<Div> {
    let (bg, fg, border, hover_bg) = match variant {
        Button::Primary => (
            palette.primary,
            palette.on_primary,
            palette.primary,
            if palette.dark { 0xbda7ff } else { 0x6135b6 },
        ),
        Button::Danger => (
            palette.danger,
            palette.on_danger,
            palette.danger,
            palette.danger,
        ),
        Button::Secondary if selected => (
            palette.primary,
            palette.on_primary,
            palette.primary,
            palette.primary,
        ),
        Button::Secondary => (
            palette.surface,
            palette.primary,
            palette.line_strong,
            palette.tonal,
        ),
        Button::Select => (palette.bg, palette.text, palette.line, palette.bg),
        Button::Tab if selected => (
            palette.surface,
            palette.primary,
            palette.surface,
            palette.surface,
        ),
        Button::Tab => (palette.track, palette.muted, palette.track, palette.hover),
        Button::Nav | Button::Sidebar if selected => {
            (palette.tonal, palette.primary, palette.tonal, palette.tonal)
        }
        Button::Nav | Button::Sidebar => (
            palette.surface,
            palette.muted,
            palette.surface,
            palette.hover,
        ),
        Button::Plain => (
            palette.surface,
            palette.primary,
            palette.surface,
            palette.hover,
        ),
    };
    let control = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .min_h(px(if matches!(variant, Button::Nav | Button::Sidebar) {
            42.
        } else {
            40.
        }))
        .px(px(match variant {
            Button::Nav | Button::Sidebar => 12.,
            Button::Tab => 13.,
            _ => 16.,
        }))
        .rounded(px(CONTROL))
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(bg))
        .when(matches!(variant, Button::Sidebar), |control| {
            control
                .bg(gpui::transparent_black())
                .border_color(gpui::transparent_black())
        })
        .text_color(rgb(fg))
        .text_size(gpui::rems((14.) / 16.))
        .font_weight(if matches!(variant, Button::Primary | Button::Danger) {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .child(label);
    let control = if matches!(variant, Button::Primary | Button::Danger) {
        control.shadow(vec![
            shadow(1., 0., 0., 0xffffff2e).inset(),
            shadow(1., 2., 0., 0x0000001f),
        ])
    } else {
        control
    };
    if disabled {
        control.opacity(0.5)
    } else {
        control
            .track_focus(focus)
            .tab_stop(true)
            .cursor_pointer()
            .hover(move |style| {
                if matches!(variant, Button::Sidebar) {
                    return style.bg(if selected {
                        gpui::transparent_black()
                    } else {
                        rgb(hover_bg).into()
                    });
                }
                style
                    .bg(rgb(hover_bg))
                    .border_color(rgb(if matches!(variant, Button::Select) {
                        palette.line_strong
                    } else {
                        border
                    }))
            })
            .active(move |style| style.opacity(0.87))
            .focus_visible(move |style| {
                style.shadow(vec![shadow(0., 0., 2.5, (palette.primary << 8) | 255)])
            })
    }
}

/// A shared pointer and keyboard activation path. Disabled controls never register it.
pub fn activate(
    control: Stateful<Div>,
    disabled: bool,
    handler: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    if disabled {
        return control;
    }
    let handler = std::rc::Rc::new(handler);
    let click = handler.clone();
    control
        .on_click(move |_, window, cx| click(window, cx))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") && !event.is_held {
                cx.stop_propagation();
                handler(window, cx);
            }
        })
}

pub fn page_inset(window: &Window) -> Pixels {
    let width = f32::from(window.viewport_size().width);
    let sidebar = (width * 0.21).clamp(200., 244.);
    let available = (width - sidebar).max(0.);
    let gutter = if width < 880. { 8. } else { 24. };
    let content = (((available - 24.) * 0.95).min(980.) - gutter).max(0.);
    px((available - content) / 2.)
}

pub fn card(palette: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(GAP))
        .p(px(20.))
        .rounded(px(CARD))
        .border_1()
        .border_color(rgb(palette.line))
        .bg(rgb(palette.surface))
        .hover(move |style| style.border_color(rgb(palette.line_strong)))
}

pub fn tabs(palette: Palette, locale: Locale) -> Div {
    locale
        .row()
        .gap(px(2.))
        .p(px(4.))
        .rounded(px(12.))
        .bg(rgb(palette.track))
}

pub fn toggle(
    palette: Palette,
    locale: Locale,
    checked: bool,
    focus: &FocusHandle,
) -> Stateful<Div> {
    let knob = div()
        .size(px(18.))
        .rounded_full()
        .bg(rgb(match (palette.dark, checked) {
            (true, true) => palette.on_primary,
            (true, false) => 0xb9bdd6,
            _ => palette.surface,
        }))
        .shadow(vec![shadow(1., 3., 0., 0x00000033)]);
    div()
        .id("toggle")
        .flex()
        .items_center()
        .w(px(42.))
        .h(px(24.))
        .px(px(3.))
        .when(checked != locale.rtl(), |item| item.justify_end())
        .rounded_full()
        .cursor_pointer()
        .track_focus(focus)
        .tab_stop(true)
        .bg(rgb(if checked {
            palette.primary
        } else if palette.dark {
            palette.line_strong
        } else {
            palette.track
        }))
        .when(!checked && !palette.dark, |item| {
            item.shadow(vec![
                shadow(0., 0., 1., (palette.line_strong << 8) | 255).inset(),
            ])
        })
        .active(|style| style.opacity(0.8))
        .focus_visible(move |style| {
            style.shadow(vec![shadow(
                0.,
                0.,
                if palette.contrast { 3. } else { 2.5 },
                (palette.primary << 8) | 255,
            )])
        })
        .child(knob)
}

pub struct Tooltip(pub SharedString, pub Palette, pub Locale);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.0.is_empty() {
            return div();
        }
        let palette = self.1;
        self.2
            .body(div())
            .max_w(px(320.))
            .text_size(gpui::rems((13.) / 16.))
            .line_height(gpui::rems((if self.2.rtl() { 23.4 } else { 20.15 }) / 16.))
            .py(px(12.))
            .px(px(14.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(palette.line_strong))
            .bg(rgb(palette.raised))
            .text_color(rgb(palette.text))
            .shadow(palette.elevation(true))
            .child(self.0.clone())
    }
}

#[derive(Default)]
pub struct PointerTooltip(Option<WeakEntity<Tooltip>>);

impl PointerTooltip {
    pub fn show(
        &mut self,
        label: SharedString,
        palette: Palette,
        locale: Locale,
        cx: &mut App,
    ) -> AnyView {
        let tooltip = cx.new(|_| Tooltip(label, palette, locale));
        self.0 = Some(tooltip.downgrade());
        tooltip.into()
    }

    pub fn update(
        &self,
        label: impl FnOnce() -> SharedString,
        palette: Palette,
        locale: Locale,
        cx: &mut App,
    ) {
        if let Some(tooltip) = &self.0 {
            let _ = tooltip.update(cx, |tooltip, cx| {
                *tooltip = Tooltip(label(), palette, locale);
                cx.notify();
            });
        }
    }
}

pub fn dialog(palette: Palette, locale: Locale, content: impl IntoElement) -> Div {
    overlay(palette, locale, 420., content)
}

pub fn sheet(palette: Palette, locale: Locale, content: impl IntoElement) -> Div {
    overlay(palette, locale, 520., content)
}

fn overlay(palette: Palette, locale: Locale, width: f32, content: impl IntoElement) -> Div {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x0b0c2078))
        .flex()
        .items_center()
        .justify_center()
        .child(
            locale
                .body(div())
                .id("dialog-body")
                .w(px(width))
                .max_w(relative(0.86))
                .max_h(relative(0.86))
                .overflow_y_scroll()
                .p(px(LARGE_GAP))
                .rounded(px(HERO))
                .bg(rgb(palette.surface))
                .shadow(palette.elevation(true))
                .child(content),
        )
}

#[cfg(test)]
mod tests {
    use super::{Accent, DesktopAssets, Locale, Palette, icon_paths};
    use gpui::AssetSource;
    #[test]
    fn original_locale_and_palette() {
        assert_eq!(Locale::English.text("Save").as_ref(), "Save");
        assert_ne!(Locale::Persian.text("Save").as_ref(), "Save");
        assert!(Locale::Persian.rtl());
        assert_eq!(Palette::new(false).primary, 0x7040cf);
        assert_eq!(Palette::new(true).accent(Accent::Pine).primary, 0x77dfbe);
    }
    #[test]
    fn original_icon_paths_resolve() {
        for (name, _) in icon_paths::PATHS {
            assert!(
                DesktopAssets
                    .load(&format!("icons/{name}.svg"))
                    .unwrap()
                    .is_some()
            );
        }
        let mirrored = DesktopAssets.load("icons/arrow-rtl.svg").unwrap().unwrap();
        assert!(
            std::str::from_utf8(&mirrored)
                .unwrap()
                .contains("scale(-1 1)")
        );
    }
}

pub fn keyboard_navigation(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    if event.keystroke.key == "tab" {
        if event.keystroke.modifiers.shift {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        cx.stop_propagation();
    }
}
