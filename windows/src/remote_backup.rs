use crate::{features, Shared};
use std::{io::Read, time::Duration};
use tauri::State;

// No account, endpoint or password is retained. The app supplies only a
// locally encrypted portable envelope to PUT. Redirects cannot carry auth.
#[tauri::command]
pub async fn webdav_backup(
    endpoint: String,
    username: String,
    secret: String,
    password: String,
    upload: bool,
    state: State<'_, Shared>,
) -> Result<String, String> {
    let url = url::Url::parse(&endpoint).map_err(|_| "Invalid HTTPS file URL")?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.path().ends_with('/')
    {
        return Err("Invalid HTTPS file URL".into());
    }
    let profile = if upload {
        if password.chars().count() < 12 {
            return Err("Use at least 12 characters.".into());
        }
        Some(
            state
                .lock()
                .map_err(|_| "Session unavailable.")?
                .profile
                .clone(),
        )
    } else {
        None
    };
    tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        const LIMIT: u64 = 16 * 1024 * 1024;
        let error = "WebDAV transfer failed. Check the URL and account.";
        let client = reqwest::blocking::Client::builder()
            .https_only(true)
            .timeout(Duration::from_secs(40))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| error)?;
        let mut request = if let Some(profile) = profile {
            let envelope = features::export_backup(&password, &profile)?;
            if envelope.len() as u64 > LIMIT {
                return Err("Backup exceeds 16 MB.".into());
            }
            client
                .put(url)
                .header("Content-Type", "application/json")
                .body(envelope)
        } else {
            client.get(url).header("Cache-Control", "no-cache")
        };
        if !username.is_empty() {
            request = request.basic_auth(username, Some(secret));
        }
        let response = request.send().map_err(|_| error)?;
        if !response.status().is_success() {
            return Err(error.into());
        }
        if upload {
            return Ok(String::new());
        }
        let mut text = String::new();
        response
            .take(LIMIT + 1)
            .read_to_string(&mut text)
            .map_err(|_| error)?;
        if text.len() as u64 > LIMIT {
            return Err("Backup exceeds 16 MB.".into());
        }
        Ok(text)
    })
    .await
    .map_err(|_| "WebDAV task failed.")?
}
