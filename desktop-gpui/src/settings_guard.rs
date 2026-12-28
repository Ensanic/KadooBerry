//! Persistent native UI settings and the Settings-only PIN.
use std::{fs, io::Write, path::Path};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use kadooberry::Client;
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;

const PIN_FILE: &str = "settings-pin.json";
const LANGUAGE_FILE: &str = "ui-language";
const PIN_ITERATIONS: u32 = 600_000;

#[derive(Serialize, Deserialize)]
struct Pin {
    salt: [u8; 16],
    hash: String,
}

impl Pin {
    fn hash(pin: &str, salt: &[u8; 16]) -> [u8; 32] {
        let mut result = [0; 32];
        pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pin.as_bytes(), salt, PIN_ITERATIONS, &mut result);
        result
    }

    fn matches(&self, pin: &str) -> Result<bool, String> {
        let mut expected = [0; 32];
        if STANDARD.decode_slice(&self.hash, &mut expected).ok() != Some(expected.len()) {
            return Err("Settings PIN record is invalid.".into());
        }
        Ok(bool::from(expected.ct_eq(&Self::hash(pin, &self.salt))))
    }
}

pub fn valid_pin(pin: &str) -> bool {
    (6..=12).contains(&pin.len()) && pin.bytes().all(|byte| byte.is_ascii_digit())
}

fn load_pin(folder: &Path) -> Result<Option<Pin>, String> {
    match fs::read(folder.join(PIN_FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| "Settings PIN record is invalid.".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub fn enabled(client: &Client) -> Result<bool, String> {
    Ok(load_pin(&client.native_ui_directory()?)?.is_some())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PinAction {
    Setup,
    Verify,
    Remove,
}

pub fn apply(action: PinAction, pin: &str, client: &Client) -> Result<bool, String> {
    if !valid_pin(pin) {
        return Err("Use 6 to 12 digits.".into());
    }
    let folder = client.native_ui_directory()?;
    let existing = load_pin(&folder)?;
    if action == PinAction::Setup {
        if existing.is_some() {
            return Err("Settings PIN already configured.".into());
        }
        let mut salt = [0; 16];
        getrandom::getrandom(&mut salt).map_err(|error| error.to_string())?;
        let record = Pin {
            salt,
            hash: STANDARD.encode(Pin::hash(pin, &salt)),
        };
        let data = serde_json::to_vec(&record).map_err(|error| error.to_string())?;
        return save_file(&folder, PIN_FILE, &data).map(|()| true);
    }
    let Some(record) = existing else {
        return Err("Settings PIN record is unavailable.".into());
    };
    if !record.matches(pin)? {
        return Ok(false);
    }
    if action == PinAction::Remove {
        fs::remove_file(folder.join(PIN_FILE)).map_err(|error| error.to_string())?;
    }
    Ok(true)
}

pub fn language(client: &Client) -> Result<Option<bool>, String> {
    let path = client.native_ui_directory()?.join(LANGUAGE_FILE);
    match fs::read_to_string(path) {
        Ok(text) => match text.as_str() {
            "system" => Ok(None),
            "en" => Ok(Some(false)),
            "fa" => Ok(Some(true)),
            _ => Err("Unknown language preference.".into()),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub fn save_language(persian: Option<bool>, client: &Client) -> Result<(), String> {
    save_file(
        &client.native_ui_directory()?,
        LANGUAGE_FILE,
        match persian {
            Some(true) => b"fa",
            Some(false) => b"en",
            None => b"system",
        },
    )
}

const SIDEBAR_FILE: &str = "ui-sidebar";

pub fn collapsed_sidebar(client: &Client) -> bool {
    client
        .native_ui_directory()
        .ok()
        .and_then(|folder| fs::read(folder.join(SIDEBAR_FILE)).ok())
        .is_some_and(|value| value == b"collapsed")
}

pub fn save_sidebar(collapsed: bool, client: &Client) -> Result<(), String> {
    save_file(
        &client.native_ui_directory()?,
        SIDEBAR_FILE,
        if collapsed { b"collapsed" } else { b"expanded" },
    )
}

pub(crate) fn save_file(folder: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let temp = folder.join(format!(".{name}.new"));
    let mut file = options.open(&temp).map_err(|error| error.to_string())?;
    file.write_all(data).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    fs::rename(temp, folder.join(name)).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::{Pin, STANDARD, valid_pin};
    use base64::Engine as _;

    #[test]
    fn pin_verification_accepts_only_the_exact_digits() {
        assert!(!valid_pin("12345"));
        assert!(!valid_pin("۱۲۳۴۵۶"));
        assert!(valid_pin("531002"));
        let salt = [38; 16];
        let record = Pin {
            salt,
            hash: STANDARD.encode(Pin::hash("531002", &salt)),
        };
        assert!(record.matches("531002").unwrap());
        assert!(!record.matches("531020").unwrap());
    }
}
