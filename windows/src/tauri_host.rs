use crate::{
    commands, leak, logs, portable_dir, profile, system, tauri_system as desktop_ui, Backend, Host,
    Request, Shared,
};
use serde_json::Value;
use tauri::{Manager, State};

#[tauri::command]
async fn dispatch(request: Request, state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::dispatch(request, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn validate_routes(rules: profile::Rules) -> Result<profile::Rules, String> {
    tauri::async_runtime::spawn_blocking(move || commands::validate_routes(rules))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn countries() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || commands::countries())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn running_apps() -> Result<Vec<system::RunningApp>, String> {
    tauri::async_runtime::spawn_blocking(move || commands::running_apps())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn browse_app() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || commands::browse_app())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn copied_config(state: State<'_, Shared>) -> Result<Option<String>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::copied_config(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn lan_info(state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::lan_info(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn export_server(id: String, state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::export_server(id, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn seal_peek(link: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || commands::seal_peek(link))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn seal_create(
    kind: String,
    payload: String,
    name: Option<String>,
    provider: Option<String>,
    user_password: Option<String>,
    creator_password: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::seal_create(
            kind,
            payload,
            name,
            provider,
            user_password,
            creator_password,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn seal_inspect(link: String, creator_password: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || commands::seal_inspect(link, creator_password))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn free_scan(
    sources: Option<Vec<String>>,
    state: State<'_, Shared>,
) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::free_scan(sources, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn free_dead_count(state: State<'_, Shared>) -> Result<usize, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::free_dead_count(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn free_clear_dead(state: State<'_, Shared>) -> Result<usize, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::free_clear_dead(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn free_sources() -> Vec<&'static str> {
    commands::free_sources()
}

#[tauri::command]
async fn traffic(state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::traffic(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn traffic_history(range: Option<String>, state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::traffic_history(range, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn simulate_route(target: String, state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::simulate_route(target, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_profiles(state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::list_profiles(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_budgets(state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::list_budgets(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn widget_state(state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::widget_state(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn timeline(limit: Option<usize>, state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::timeline(limit, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clear_timeline(state: State<'_, Shared>) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::clear_timeline(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn server_health(id: Option<String>, state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::server_health(id, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clear_server_health(id: Option<String>, state: State<'_, Shared>) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::clear_server_health(id, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn save_backup(password: String, state: State<'_, Shared>) -> Result<bool, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::save_backup(password, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn export_backup(password: String, state: State<'_, Shared>) -> Result<String, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::export_backup(password, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn check_update(state: State<'_, Shared>, beta: Option<bool>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::check_update(&state, beta))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn quality_check(state: State<'_, Shared>, service: String) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::quality_check(&state, service))
        .await
        .map_err(|_| "Test unavailable")?
}

#[tauri::command]
async fn path_test(state: State<'_, Shared>) -> Result<[Option<u64>; 3], String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::path_test(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn speed_sample(upload: bool, state: State<'_, Shared>) -> Result<f64, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::speed_sample(upload, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn map_origin(state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::map_origin(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn network_epoch() -> u64 {
    commands::network_epoch()
}

#[tauri::command]
async fn public_ip(state: State<'_, Shared>) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::public_ip(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn start_leak_test(state: State<'_, Shared>) -> Result<String, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::start_leak_test(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn finish_leak_test(state: State<'_, Shared>) -> Result<leak::Report, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::finish_leak_test(&state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn core_version() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || commands::core_version())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ping(id: String, state: State<'_, Shared>) -> Result<u64, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::ping(id, &state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn set_language(app: tauri::AppHandle, persian: bool, logo: Option<String>) {
    desktop_ui::set_language(&app, persian, logo.as_deref());
}

#[tauri::command]
fn tray_privacy(hidden: bool, state: State<'_, Shared>) {
    let _ = commands::set_privacy(&state, hidden);
}

// This must remain async so creating a window does not deadlock WebView2.
#[tauri::command]
async fn toggle_mini_window(show: Option<bool>, app: tauri::AppHandle) -> Result<bool, String> {
    desktop_ui::toggle_mini_window(&app, show)
}

#[tauri::command]
fn local_control(action: String, state: State<'_, Shared>) -> Result<Value, String> {
    commands::local_control(action, &state)
}

#[tauri::command]
async fn network_echo(
    state: State<'_, Shared>,
    ttl: u8,
    size: u16,
) -> Result<(bool, Option<String>), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || commands::network_echo(&state, ttl, size))
        .await
        .map_err(|_| "Test unavailable")?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn webdav_backup(
    endpoint: String,
    username: String,
    secret: String,
    password: String,
    upload: bool,
    expected: Option<String>,
    inspect: Option<bool>,
    state: State<'_, Shared>,
) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        commands::webdav_backup(
            endpoint, username, secret, password, upload, expected, inspect, &state,
        )
    })
    .await
    .map_err(|_| "WebDAV task failed.")?
}

#[tauri::command]
async fn install_update(
    app: tauri::AppHandle,
    state: State<'_, Shared>,
    version: String,
    stage_only: Option<bool>,
    quiet: Option<bool>,
) -> Result<String, String> {
    use tauri::Emitter;
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|_| "Cache unavailable.")?;
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        commands::install_update(
            &state,
            cache,
            version,
            stage_only,
            quiet,
            |progress| {
                let _ = app.emit_to("main", "update-progress", progress);
            },
            || app.exit(0),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn run() {
    if Backend::run_proxy_watcher_if_requested() {
        return;
    }
    tauri::Builder::default()
        .setup(|app| {
            let folder = match portable_dir() {
                Some(folder) => folder,
                None => app.path().app_local_data_dir()?,
            };
            let exit = app.handle().clone();
            let runtime = tauri::async_runtime::handle();
            let mut backend = Backend::open(
                folder,
                runtime.inner(),
                Host::Reference(Box::new(move || exit.exit(0))),
            )
            .map_err(std::io::Error::other)?;
            let client = backend.client();
            app.manage(client.clone());
            if let Err(err) = desktop_ui::tray(app.handle()) {
                if let Ok(client) = client.lock() {
                    client.engine.report(
                        logs::Level::Warning,
                        format!("System tray unavailable: {err}"),
                    );
                }
            }
            backend
                .start(Some(desktop_ui::tray_update(app.handle().clone())))
                .map_err(std::io::Error::other)?;
            app.manage(std::sync::Mutex::new(backend));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                if window.app_handle().tray_by_id("main").is_some()
                    && window
                        .state::<Shared>()
                        .lock()
                        .is_ok_and(|c| c.profile.preferences.tray)
                {
                    api.prevent_close();
                    let _ = window.hide();
                } else if let Some(mini) = window.get_webview_window("mini") {
                    let _ = mini.destroy();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            dispatch,
            countries,
            ping,
            validate_routes,
            running_apps,
            browse_app,
            copied_config,
            lan_info,
            export_server,
            traffic,
            traffic_history,
            simulate_route,
            list_profiles,
            list_budgets,
            widget_state,
            toggle_mini_window,
            timeline,
            clear_timeline,
            server_health,
            clear_server_health,
            export_backup,
            save_backup,
            set_language,
            tray_privacy,
            check_update,
            public_ip,
            map_origin,
            network_epoch,
            webdav_backup,
            network_echo,
            local_control,
            path_test,
            quality_check,
            speed_sample,
            start_leak_test,
            finish_leak_test,
            core_version,
            install_update,
            seal_peek,
            seal_create,
            seal_inspect,
            free_scan,
            free_dead_count,
            free_clear_dead,
            free_sources
        ])
        .build(tauri::generate_context!())
        .expect("KadooBerry could not load its profile")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Ok(mut backend) = app.state::<std::sync::Mutex<Backend>>().lock() {
                    backend.shutdown();
                }
            }
        });
}
