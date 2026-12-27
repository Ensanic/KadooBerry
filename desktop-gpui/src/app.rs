use std::{cell::Cell, process::ExitCode, rc::Rc};

use gpui::{
    App, AppContext, AsyncApp, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};

use crate::shell::Shell;

pub fn run() -> ExitCode {
    let exit_code = Rc::new(Cell::new(ExitCode::SUCCESS));
    let startup_status = exit_code.clone();

    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            if cx.displays().is_empty() {
                eprintln!("KadooBerry GPUI requires an active graphical session.");
                startup_status.set(ExitCode::FAILURE);
                // The Linux platform starts its event loop after this launch callback.
                cx.spawn(async |cx: &mut AsyncApp| {
                    let _ = cx.try_update(|cx| cx.quit());
                })
                .detach();
                return;
            }

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("KadooBerry GPUI".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1090.), px(800.)),
                    cx,
                ))),
                window_min_size: Some(size(px(760.), px(620.))),
                app_id: Some("ir.kasra.kasrang.gpui".into()),
                ..Default::default()
            };
            let opening = cx.open_window(options, |window, cx| cx.new(|cx| Shell::new(window, cx)));

            cx.spawn(async move |cx: &mut AsyncApp| match opening.await {
                Ok(_) => {
                    let _ = cx.try_update(|cx| cx.activate(true));
                }
                Err(error) => {
                    eprintln!("KadooBerry GPUI could not open its window: {error:#}");
                    startup_status.set(ExitCode::FAILURE);
                    let _ = cx.try_update(|cx| cx.quit());
                }
            })
            .detach();
        });

    exit_code.get()
}
