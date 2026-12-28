#[cfg(not(any(target_os = "linux", target_os = "windows")))]
compile_error!("The KadooBerry GPUI foundation targets Windows and Linux.");

#[cfg(any(target_os = "linux", target_os = "windows"))]
mod activity;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod app;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod appearance_preferences;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod diagnostics;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod display_settings;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod free_configs;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod guide;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod home;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod home_layout;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod mini;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod preview_updates;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod profiles;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod protected_links;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod resolver;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod route_map;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod schedule;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod servers;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod settings;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod settings_guard;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod shell;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod split;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod state;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod support;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod tray;

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn main() -> std::process::ExitCode {
    #[cfg(all(debug_assertions, feature = "gallery"))]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--gallery")
    {
        return gallery::run();
    }
    if kadooberry::Backend::run_proxy_watcher_if_requested() {
        return std::process::ExitCode::SUCCESS;
    }
    app::run()
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod design;

#[cfg(all(
    debug_assertions,
    feature = "gallery",
    any(target_os = "linux", target_os = "windows")
))]
mod gallery;
