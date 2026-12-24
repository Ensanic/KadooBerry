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
    expected: Option<String>,
    inspect: Option<bool>,
    state: State<'_, Shared>,
) -> Result<serde_json::Value, String> {
    let url = url::Url::parse(&endpoint).map_err(|_| "Invalid HTTPS file URL")?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.path().ends_with('/')
    {
        return Err("Invalid HTTPS file URL".into());
    }
    let inspect = inspect.unwrap_or(false);
    if let Some(tag) = &expected {
        if !(tag.starts_with('"')
            && tag.ends_with('"')
            && tag.len() >= 2
            && !tag[1..tag.len() - 1]
                .chars()
                .any(|c| c == '"' || (c as u32) < 33))
        {
            return Err("Sync needs a strong ETag.".into());
        }
    }
    let profile = if expected.is_some() || upload {
        if upload && password.chars().count() < 12 {
            return Err("Use at least 12 characters.".into());
        }
        let client = state.lock().map_err(|_| "Session unavailable.")?;
        if expected.is_some()
            && (client.profile.preferences.ultra_low_usage
                || crate::system::private_session()
                || client.in_session()
                || client.holding_back())
        {
            return Err("Sync paused".into());
        }
        if upload {
            Some((client.profile.clone(), client.revision))
        } else {
            None
        }
    } else {
        None
    };
    tauri::async_runtime::spawn_blocking(move || -> Result<serde_json::Value, String> {
        const LIMIT: u64 = 16 * 1024 * 1024;
        let error = "WebDAV transfer failed. Check the URL and account.";
        let client = reqwest::blocking::Client::builder()
            .https_only(true)
            .timeout(Duration::from_secs(40))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| error)?;
        let revision = profile.as_ref().map(|(_, revision)| *revision);
        let mut request = if inspect {
            client.head(url).header("Cache-Control", "no-cache")
        } else if let Some((profile, _)) = profile {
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
        if let Some(tag) = expected {
            request = request.header("If-Match", tag);
        }
        if !username.is_empty() {
            request = request.basic_auth(username, Some(secret));
        }
        let response = request.send().map_err(|_| error)?;
        if response.status().as_u16() == 412 {
            return Err("Remote backup changed. Sync stopped.".into());
        }
        if !response.status().is_success() {
            return Err(error.into());
        }
        let tag = response
            .headers()
            .get("ETag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        if upload || inspect {
            return Ok(serde_json::json!({"etag":tag,"revision":revision}));
        }
        let mut text = String::new();
        response
            .take(LIMIT + 1)
            .read_to_string(&mut text)
            .map_err(|_| error)?;
        if text.len() as u64 > LIMIT {
            return Err("Backup exceeds 16 MB.".into());
        }
        Ok(serde_json::json!({"etag":tag,"data":text}))
    })
    .await
    .map_err(|_| "WebDAV task failed.")?
}
