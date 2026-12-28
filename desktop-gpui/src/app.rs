use std::{
    cell::{Cell, RefCell},
    process::ExitCode,
    rc::Rc,
};

use gpui::{
    App, AppContext, AsyncApp, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};

use kadooberry::Backend;
use tokio::{runtime, sync::oneshot};

use crate::shell::Shell;

pub fn run() -> ExitCode {
    let runtime = match runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(1)
        .thread_name("kadooberry-service")
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("KadooBerry GPUI could not start the desktop service: {error}");
            return ExitCode::FAILURE;
        }
    };
    let runtime_handle = runtime.handle().clone();
    let backend = Rc::new(RefCell::new(None));
    let started_backend = backend.clone();
    let exit_code = Rc::new(Cell::new(ExitCode::SUCCESS));
    let startup_status = exit_code.clone();

    gpui_platform::application()
        .with_assets(crate::design::DesktopAssets)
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

            crate::design::input::bind_keys(cx);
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
            let (ready, receiver) = oneshot::channel();
            let opening = cx.open_window(options, move |window, cx| {
                let shell = cx.new(|cx| Shell::new(window, receiver, cx));
                let target = shell.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    let _ = target.update(cx, |shell, cx| shell.close_main(window, cx));
                    false
                });
                shell
            });

            cx.spawn(async move |cx: &mut AsyncApp| match opening.await {
                Ok(_) => {
                    let worker_runtime = runtime_handle.clone();
                    *started_backend.borrow_mut() =
                        Some(runtime_handle.spawn_blocking(move || {
                            let backend = Backend::open_native(&worker_runtime);
                            let result =
                                backend.as_ref().map(Backend::client).map_err(Clone::clone);
                            let _ = ready.send(result);
                            backend
                        }));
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

    // The window loop has ended. Wait for an in-flight open before dropping the
    // session owner, and stop the engines before shutting down the Tokio runtime.
    if let Some(startup) = backend.borrow_mut().take() {
        match runtime.block_on(startup) {
            Ok(Ok(backend)) => drop(backend),
            Ok(Err(error)) => {
                eprintln!("KadooBerry GPUI desktop service failed: {error}");
                return ExitCode::FAILURE;
            }
            Err(error) => {
                eprintln!("KadooBerry GPUI desktop service task failed: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    exit_code.get()
}
