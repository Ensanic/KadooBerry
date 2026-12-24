use crate::Shared;
use tauri::State;

// No free-form host, command or flag crosses the IPC boundary.
#[tauri::command]
pub async fn network_echo(
    state: State<'_, Shared>,
    ttl: u8,
    size: u16,
) -> Result<(bool, Option<String>), String> {
    let unavailable = "Test unavailable";
    if !(ttl == 64 || (1..=16).contains(&ttl))
        || !matches!(size, 0 | 1280 | 1360 | 1400 | 1420 | 1450 | 1492 | 1500)
        || (size != 0 && ttl != 64)
    {
        return Err(unavailable.into());
    }
    {
        let client = state.lock().map_err(|_| unavailable)?;
        if client.in_session()
            || client.holding_back()
            || client.profile.preferences.ultra_low_usage
            || crate::system::private_session()
        {
            return Err(unavailable.into());
        }
    }
    #[cfg(not(windows))]
    return Err(unavailable.into());
    #[cfg(windows)]
    tauri::async_runtime::spawn_blocking(move || -> Result<(bool, Option<String>), String> {
        use std::{net::Ipv4Addr, os::windows::process::CommandExt, process::Command};
        let root = std::env::var_os("SystemRoot").ok_or(unavailable)?;
        let mut cmd = Command::new(
            std::path::PathBuf::from(root)
                .join("System32")
                .join("PING.EXE"),
        );
        cmd.creation_flags(0x08000000)
            .args(["-4", "-n", "1", "-w", "1000", "-i"])
            .arg(ttl.to_string());
        if size != 0 {
            cmd.args(["-f", "-l"]).arg((size - 28).to_string());
        }
        let output = cmd.arg("1.1.1.1").output().map_err(|_| unavailable)?;
        let text = String::from_utf8_lossy(&output.stdout);
        let reply = text.to_ascii_uppercase().contains("TTL=");
        let hop = text
            .lines()
            .filter_map(|s| s.split_once(':'))
            .filter_map(|(prefix, _)| prefix.split_whitespace().last()?.parse::<Ipv4Addr>().ok())
            .find(|ip| ip.octets() != [1, 1, 1, 1]);
        Ok((
            reply,
            if reply {
                Some("1.1.1.1".into())
            } else {
                hop.map(|ip| ip.to_string())
            },
        ))
    })
    .await
    .map_err(|_| unavailable)?
}
