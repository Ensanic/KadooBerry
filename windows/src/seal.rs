//! Offline sealed `kadooberry://v1/...` config & subscription format.
//! Supports 1-click app-sealed mode (build-time `KADOOBERRY_SEAL_KEY`) and
//! user-password-locked mode, plus an optional creator recovery envelope so
//! VPN providers can always decrypt and inspect their own links offline.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{compiler_fence, Ordering};

use crate::features::{aes_gcm_crypt, derive_key, random_bytes};

pub const PREFIX: &str = "kadooberry://v1/";
const APP_ITERATIONS: u64 = 60_000;
const PASS_ITERATIONS: u64 = 150_000;
const MAX_PAYLOAD_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SealedContent {
    pub kind: String, // "config" or "subscription"
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub name: String,
    pub payload: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SealPreview {
    pub mode: String, // "app" or "pass"
    pub provider: String,
    pub has_creator_envelope: bool,
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    v: u8,
    m: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    p: String,
    s: String,
    n: String,
    c: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cs: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cc: Option<String>,
}

pub fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        // SAFETY: b is a valid mutable reference to an element of buf.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

fn app_seal_secret() -> String {
    let raw = option_env!("KADOOBERRY_SEAL_KEY")
        .filter(|s| !s.is_empty())
        .unwrap_or("kadooberry-dev-seal-key-v1");
    format!("kb-seal-v1:{raw}")
}

pub fn is_sealed(input: &str) -> bool {
    input.trim().starts_with(PREFIX)
}

fn parse_envelope(link: &str) -> Result<Envelope, String> {
    let body = link
        .trim()
        .strip_prefix(PREFIX)
        .ok_or("Not a valid kadooberry:// link.")?;
    let raw = URL_SAFE_NO_PAD
        .decode(body.trim())
        .map_err(|_| "Corrupted kadooberry:// link.")?;
    if raw.len() > MAX_PAYLOAD_BYTES * 2 {
        return Err("Protected link is too large.".into());
    }
    let env: Envelope =
        serde_json::from_slice(&raw).map_err(|_| "Invalid kadooberry:// envelope.")?;
    if env.v != 1 || (env.m != "app" && env.m != "pass") {
        return Err("Unsupported kadooberry:// link version.".into());
    }
    Ok(env)
}

pub fn peek(link: &str) -> Result<SealPreview, String> {
    let env = parse_envelope(link)?;
    Ok(SealPreview {
        mode: env.m,
        provider: env.p,
        has_creator_envelope: env.cc.is_some(),
    })
}

fn encrypt_box(
    secret: &str,
    iterations: u64,
    plain: &[u8],
) -> Result<(String, String, String), String> {
    let salt = random_bytes(16)?;
    let nonce = random_bytes(12)?;
    let mut key = derive_key(secret, &salt, iterations)?;
    let mut tag = [0u8; 16];
    let res = aes_gcm_crypt(true, &key, &nonce, plain, &mut tag);
    zeroize_bytes(&mut key);
    let mut ct = res?;
    ct.extend_from_slice(&tag);
    Ok((
        URL_SAFE_NO_PAD.encode(&salt),
        URL_SAFE_NO_PAD.encode(&nonce),
        URL_SAFE_NO_PAD.encode(&ct),
    ))
}

fn decrypt_box(
    secret: &str,
    iterations: u64,
    salt_b64: &str,
    nonce_b64: &str,
    ct_b64: &str,
) -> Result<Vec<u8>, String> {
    let salt = URL_SAFE_NO_PAD
        .decode(salt_b64)
        .map_err(|_| "Corrupted link salt.")?;
    let nonce = URL_SAFE_NO_PAD
        .decode(nonce_b64)
        .map_err(|_| "Corrupted link nonce.")?;
    let ct = URL_SAFE_NO_PAD
        .decode(ct_b64)
        .map_err(|_| "Corrupted link payload.")?;
    if nonce.len() != 12 || ct.len() < 16 {
        return Err("Corrupted link payload.".into());
    }
    let (body, tag_slice) = ct.split_at(ct.len() - 16);
    let mut tag = [0u8; 16];
    tag.copy_from_slice(tag_slice);
    let mut key = derive_key(secret, &salt, iterations)?;
    let res = aes_gcm_crypt(false, &key, &nonce, body, &mut tag);
    zeroize_bytes(&mut key);
    res.map_err(|_| "Wrong password or invalid kadooberry:// link.".into())
}

pub fn create(
    kind: &str,
    payload: &str,
    name: &str,
    provider: &str,
    user_password: Option<&str>,
    creator_password: Option<&str>,
) -> Result<String, String> {
    let payload = payload.trim();
    if payload.is_empty() {
        return Err("Enter a config link or subscription URL.".into());
    }
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err("Payload is too large for a sealed link.".into());
    }
    let kind = if kind == "subscription" {
        if !payload.starts_with("https://") && !payload.starts_with("http://") {
            return Err("Subscription payload must start with https:// or http://.".into());
        }
        "subscription"
    } else {
        "config"
    };
    let provider: String = provider.trim().chars().take(48).collect();
    let name: String = name.trim().chars().take(64).collect();
    let content = SealedContent {
        kind: kind.into(),
        provider: provider.clone(),
        name,
        payload: payload.into(),
    };
    let mut plain = serde_json::to_vec(&content).map_err(|e| e.to_string())?;

    let user_pass = user_password.map(str::trim).filter(|s| !s.is_empty());
    let (mode, secret, iterations) = if let Some(pass) = user_pass {
        if pass.chars().count() < 4 {
            zeroize_bytes(&mut plain);
            return Err("User password must be at least 4 characters.".into());
        }
        ("pass".to_owned(), pass.to_owned(), PASS_ITERATIONS)
    } else {
        ("app".to_owned(), app_seal_secret(), APP_ITERATIONS)
    };
    let (s, n, c) = match encrypt_box(&secret, iterations, &plain) {
        Ok(v) => v,
        Err(e) => {
            zeroize_bytes(&mut plain);
            return Err(e);
        }
    };

    let creator_pass = creator_password.map(str::trim).filter(|s| !s.is_empty());
    let (cs, cn, cc) = if let Some(cpass) = creator_pass {
        if cpass.chars().count() < 4 {
            zeroize_bytes(&mut plain);
            return Err("Creator password must be at least 4 characters.".into());
        }
        match encrypt_box(cpass, PASS_ITERATIONS, &plain) {
            Ok((cs, cn, cc)) => (Some(cs), Some(cn), Some(cc)),
            Err(e) => {
                zeroize_bytes(&mut plain);
                return Err(e);
            }
        }
    } else {
        (None, None, None)
    };
    zeroize_bytes(&mut plain);

    let env = Envelope {
        v: 1,
        m: mode,
        p: provider,
        s,
        n,
        c,
        cs,
        cn,
        cc,
    };
    let encoded = serde_json::to_vec(&env).map_err(|e| e.to_string())?;
    Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(encoded)))
}

pub fn open(link: &str, user_password: Option<&str>) -> Result<SealedContent, String> {
    let env = parse_envelope(link)?;
    let (secret, iterations) = if env.m == "pass" {
        let pass = user_password
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("PASSWORD_REQUIRED")?;
        (pass.to_owned(), PASS_ITERATIONS)
    } else {
        (app_seal_secret(), APP_ITERATIONS)
    };
    let mut plain = decrypt_box(&secret, iterations, &env.s, &env.n, &env.c)?;
    let parsed: Result<SealedContent, _> = serde_json::from_slice(&plain);
    zeroize_bytes(&mut plain);
    parsed.map_err(|_| "Corrupted sealed content.".into())
}

pub fn inspect(link: &str, creator_password: &str) -> Result<SealedContent, String> {
    let pass = creator_password.trim();
    if pass.is_empty() {
        return Err("Enter the creator password.".into());
    }
    let env = parse_envelope(link)?;
    let mut plain = if let (Some(cs), Some(cn), Some(cc)) = (&env.cs, &env.cn, &env.cc) {
        decrypt_box(pass, PASS_ITERATIONS, cs, cn, cc)?
    } else if env.m == "pass" {
        decrypt_box(pass, PASS_ITERATIONS, &env.s, &env.n, &env.c)?
    } else {
        return Err("This link has no creator password set.".into());
    };
    let parsed: Result<SealedContent, _> = serde_json::from_slice(&plain);
    zeroize_bytes(&mut plain);
    parsed.map_err(|_| "Corrupted sealed content.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_sealed_and_creator_inspect_roundtrip() {
        let link = create(
            "subscription",
            "https://panel.example/sub/secret-token",
            "VIP Sub",
            "EnsanicVPN",
            None,
            Some("creator-pass-99"),
        )
        .unwrap();
        assert!(is_sealed(&link));
        assert!(!link.contains("secret-token"));

        let prev = peek(&link).unwrap();
        assert_eq!(prev.mode, "app");
        assert_eq!(prev.provider, "EnsanicVPN");
        assert!(prev.has_creator_envelope);

        let opened = open(&link, None).unwrap();
        assert_eq!(opened.kind, "subscription");
        assert_eq!(opened.provider, "EnsanicVPN");
        assert_eq!(opened.name, "VIP Sub");
        assert_eq!(opened.payload, "https://panel.example/sub/secret-token");

        assert!(inspect(&link, "wrong-pass").is_err());
        let inspected = inspect(&link, "creator-pass-99").unwrap();
        assert_eq!(inspected, opened);
    }

    #[test]
    fn password_sealed_requires_password() {
        let link = create(
            "config",
            "vless://uuid@host.example:443?security=tls#Test",
            "",
            "FastNet",
            Some("user-1234"),
            None,
        )
        .unwrap();
        assert_eq!(open(&link, None).unwrap_err(), "PASSWORD_REQUIRED");
        assert!(open(&link, Some("wrong")).is_err());
        let opened = open(&link, Some("user-1234")).unwrap();
        assert_eq!(opened.kind, "config");
        assert_eq!(opened.provider, "FastNet");
        assert!(opened.payload.starts_with("vless://"));
    }
}
