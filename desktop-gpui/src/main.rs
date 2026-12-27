#[cfg(not(any(target_os = "linux", target_os = "windows")))]
compile_error!("The KadooBerry GPUI foundation targets Windows and Linux.");

#[cfg(any(target_os = "linux", target_os = "windows"))]
mod app;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod shell;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod state;

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn main() -> std::process::ExitCode {
    if kadooberry::Backend::run_proxy_watcher_if_requested() {
        return std::process::ExitCode::SUCCESS;
    }
    app::run()
}
