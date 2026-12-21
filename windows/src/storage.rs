use crate::profile::Profile;
use std::{fs, path::Path, ptr};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};

// DPAPI is tied to the signed-in Windows account. Never fall back to plaintext.
fn protect(input: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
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

pub fn load(folder: &Path) -> Result<Profile, String> {
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let encrypted = match fs::read(folder.join("profile.bin")) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Profile::default()),
        Err(err) => return Err(err.to_string()),
        Ok(data) => data,
    };
    let mut profile: Profile =
        serde_json::from_slice(&protect(&encrypted, false)?).map_err(|e| e.to_string())?;
    profile.preferences.rules.migrate();
    Ok(profile)
}

pub fn save(folder: &Path, profile: &Profile) -> Result<(), String> {
    let bytes = serde_json::to_vec(profile).map_err(|e| e.to_string())?;
    let temp = folder.join("profile.new");
    fs::write(&temp, protect(&bytes, true)?).map_err(|e| e.to_string())?;
    fs::rename(temp, folder.join("profile.bin")).map_err(|e| e.to_string())
}
