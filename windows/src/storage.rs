use crate::profile::Profile;
use std::{fs, path::Path};

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr;
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };

    // DPAPI is tied to the signed-in Windows account. Never fall back to plaintext.
    pub fn protect(
        _folder: &std::path::Path,
        input: &[u8],
        encrypt: bool,
    ) -> Result<Vec<u8>, String> {
        let source = CRYPT_INTEGER_BLOB {
            cbData: input.len().try_into().map_err(|_| "Profile too large.")?,
            pbData: input.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        // SAFETY: source borrows input until the synchronous API returns. On success
        // DPAPI owns a single LocalAlloc buffer, which is copied and freed here.
        unsafe {
            let ok = if encrypt {
                CryptProtectData(
                    &source,
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &source,
                    ptr::null_mut(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            };
            if ok == 0 {
                return Err(format!(
                    "Windows profile storage failed. {}",
                    std::io::Error::last_os_error()
                ));
            }
            let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(output.pbData.cast());
            Ok(bytes)
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use aes_gcm::{
        aead::{Aead, KeyInit},
        Aes256Gcm, Nonce,
    };
    use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path};

    fn load_or_create_key(folder: &Path) -> Result<[u8; 32], String> {
        let key_path = folder.join("profile.key");
        if let Ok(bytes) = fs::read(&key_path) {
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return Ok(key);
            }
        }
        let mut key = [0u8; 32];
        getrandom::getrandom(&mut key).map_err(|e| e.to_string())?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&key_path)
            .map_err(|e| e.to_string())?;
        file.write_all(&key).map_err(|e| e.to_string())?;
        Ok(key)
    }

    pub fn protect(folder: &Path, input: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
        let key = load_or_create_key(folder)?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| "Cipher init failed.")?;
        if encrypt {
            let mut nonce_bytes = [0u8; 12];
            getrandom::getrandom(&mut nonce_bytes).map_err(|e| e.to_string())?;
            let ct = cipher
                .encrypt(Nonce::from_slice(&nonce_bytes), input)
                .map_err(|_| "Profile encryption failed.")?;
            let mut out = Vec::with_capacity(12 + ct.len());
            out.extend_from_slice(&nonce_bytes);
            out.extend_from_slice(&ct);
            Ok(out)
        } else {
            if input.len() < 28 {
                return Err("Corrupted profile file.".into());
            }
            let (nonce_bytes, ct) = input.split_at(12);
            cipher
                .decrypt(Nonce::from_slice(nonce_bytes), ct)
                .map_err(|_| "Profile decryption failed.".into())
        }
    }
}

pub(crate) use platform::protect;

pub fn load(folder: &Path) -> Result<Profile, String> {
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let encrypted = match fs::read(folder.join("profile.bin")) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Profile::default()),
        Err(err) => return Err(err.to_string()),
        Ok(data) => data,
    };
    let mut profile: Profile =
        serde_json::from_slice(&platform::protect(folder, &encrypted, false)?)
            .map_err(|e| e.to_string())?;
    profile.preferences.rules.migrate();
    Ok(profile)
}

pub fn save(folder: &Path, profile: &Profile) -> Result<(), String> {
    let bytes = serde_json::to_vec(profile).map_err(|e| e.to_string())?;
    let temp = folder.join("profile.new");
    fs::write(&temp, platform::protect(folder, &bytes, true)?).map_err(|e| e.to_string())?;
    fs::rename(temp, folder.join("profile.bin")).map_err(|e| e.to_string())
}
