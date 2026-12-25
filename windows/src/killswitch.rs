//! Kill Switch: while it is engaged, only the tunnel and the core may reach the internet.
//!
//! The rules never outlive the app. Windows removes them with the session that added
//! them, and on Linux a small watcher does so once the app's end of a pipe closes.

/// Marks the core's own connections on Linux, so the firewall can tell them apart.
#[cfg(not(target_os = "windows"))]
pub const MARK: u32 = 0x4b42;

/// The rules stay in place until this is dropped.
pub struct Lock(#[allow(dead_code)] os::Guard, pub bool);

impl Lock {
    #[cfg(target_os = "windows")]
    pub fn rules_present(&self) -> bool {
        self.0.rules_present()
    }
    #[allow(dead_code)]
    pub fn engage(core: &std::path::Path) -> Result<Self, String> {
        os::engage(std::path::Path::new("/tmp"), core).map(|guard| Self(guard, false))
    }
    pub fn for_transport(folder: &std::path::Path, tuic: bool) -> Result<Self, String> {
        let path = if tuic {
            crate::engine::transport_exe()?
        } else {
            crate::engine::xray()?
        };
        os::engage(folder, &path).map(|guard| Self(guard, tuic))
    }
}

pub use os::supported;

#[cfg(target_os = "windows")]
mod os {
    use std::{net::Ipv6Addr, os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
    use windows_sys::{
        core::GUID,
        Win32::{
            Foundation::HANDLE, NetworkManagement::WindowsFilteringPlatform::*,
            System::Rpc::RPC_C_AUTHN_WINNT,
        },
    };

    const SUBLAYER: GUID = GUID::from_u128(0x6b61646f_6f62_4572_9279_6b696c6c7377);
    const TUNNEL_V4: u32 = u32::from_be_bytes([172, 19, 0, 1]);
    const TUNNEL_V6: Ipv6Addr = Ipv6Addr::new(0xfd00, 0xac13, 0, 0, 0, 0, 0, 1);
    const LOCAL_V4: [([u8; 4], u32); 6] = [
        ([10, 0, 0, 0], 8),
        ([172, 16, 0, 0], 12),
        ([192, 168, 0, 0], 16),
        ([169, 254, 0, 0], 16),
        ([224, 0, 0, 0], 4),
        ([255, 255, 255, 255], 32),
    ];
    const LOCAL_V6: [(u16, u8); 3] = [(0xfe80, 10), (0xfc00, 7), (0xff00, 8)];

    // Within the sublayer, the matching filter with the highest weight decides.
    const TRUSTED: u8 = 12;
    const NO_DNS: u8 = 8;
    const LOCAL: u8 = 4;
    const EVERYTHING: u8 = 0;

    pub struct Guard(
        HANDLE,
        std::cell::RefCell<Vec<(u64, u32)>>,
        std::cell::Cell<Option<(std::time::Instant, bool)>>,
    );
    // The desktop mutex serializes access to the filter engine and its dynamic session.
    unsafe impl Send for Guard {}

    impl Drop for Guard {
        fn drop(&mut self) {
            // Closing a dynamic session removes everything it added.
            unsafe { FwpmEngineClose0(self.0) };
        }
    }

    enum Match {
        App(*mut FWP_BYTE_BLOB),
        Loopback,
        Protocol(u8),
        RemotePort(u16),
        Local4(u32),
        Local6(Ipv6Addr),
        Remote4(u32, u32),
        Remote6(Ipv6Addr, u8),
    }

    fn check(code: u32) -> Result<(), String> {
        match code {
            0 => Ok(()),
            _ => Err(format!(
                "Windows refused the Kill Switch rules (0x{code:08x})."
            )),
        }
    }

    pub fn supported() -> Result<(), String> {
        Ok(())
    }

    impl Guard {
        pub fn rules_present(&self) -> bool {
            if let Some((at, ok)) = self.2.get() {
                if at.elapsed() < std::time::Duration::from_secs(30) {
                    return ok;
                }
            }
            let rules = self.1.borrow();
            let ok = !rules.is_empty()
                && rules.iter().all(|&(id, action)| {
                    let mut filter = null_mut();
                    // WFP owns the returned allocation. Only inspect the fixed header.
                    unsafe {
                        if FwpmFilterGetById0(self.0, id, &mut filter) != 0 || filter.is_null() {
                            return false;
                        }
                        let matched = (*filter).filterId == id
                            && (*filter).action.r#type == action
                            && (*filter).subLayerKey.data1 == SUBLAYER.data1
                            && (*filter).subLayerKey.data2 == SUBLAYER.data2
                            && (*filter).subLayerKey.data3 == SUBLAYER.data3
                            && (*filter).subLayerKey.data4 == SUBLAYER.data4;
                        FwpmFreeMemory0(&mut filter.cast());
                        matched
                    }
                });
            self.2.set(Some((std::time::Instant::now(), ok)));
            ok
        }

        fn add(
            &self,
            layer: GUID,
            weight: u8,
            permit: bool,
            matches: &[Match],
        ) -> Result<(), String> {
            // Addresses are passed by pointer, so they have to stay put until the call.
            let mut v4 = Vec::with_capacity(matches.len());
            let mut v6 = Vec::with_capacity(matches.len());
            let mut conditions = Vec::with_capacity(matches.len());
            for item in matches {
                let mut condition = FWPM_FILTER_CONDITION0 {
                    matchType: FWP_MATCH_EQUAL,
                    ..Default::default()
                };
                let value = &mut condition.conditionValue;
                match *item {
                    Match::App(blob) => {
                        condition.fieldKey = FWPM_CONDITION_ALE_APP_ID;
                        value.r#type = FWP_BYTE_BLOB_TYPE;
                        value.Anonymous.byteBlob = blob;
                    }
                    Match::Loopback => {
                        condition.fieldKey = FWPM_CONDITION_FLAGS;
                        condition.matchType = FWP_MATCH_FLAGS_ALL_SET;
                        value.r#type = FWP_UINT32;
                        value.Anonymous.uint32 = FWP_CONDITION_FLAG_IS_LOOPBACK;
                    }
                    Match::Protocol(number) => {
                        condition.fieldKey = FWPM_CONDITION_IP_PROTOCOL;
                        value.r#type = FWP_UINT8;
                        value.Anonymous.uint8 = number;
                    }
                    Match::RemotePort(port) => {
                        condition.fieldKey = FWPM_CONDITION_IP_REMOTE_PORT;
                        value.r#type = FWP_UINT16;
                        value.Anonymous.uint16 = port;
                    }
                    Match::Local4(addr) | Match::Remote4(addr, _) => {
                        let (field, mask) = match *item {
                            Match::Remote4(_, mask) => (FWPM_CONDITION_IP_REMOTE_ADDRESS, mask),
                            _ => (FWPM_CONDITION_IP_LOCAL_ADDRESS, u32::MAX),
                        };
                        v4.push(FWP_V4_ADDR_AND_MASK { addr, mask });
                        condition.fieldKey = field;
                        value.r#type = FWP_V4_ADDR_MASK;
                        value.Anonymous.v4AddrMask = v4.last_mut().unwrap();
                    }
                    Match::Local6(addr) | Match::Remote6(addr, _) => {
                        let (field, length) = match *item {
                            Match::Remote6(_, length) => (FWPM_CONDITION_IP_REMOTE_ADDRESS, length),
                            _ => (FWPM_CONDITION_IP_LOCAL_ADDRESS, 128),
                        };
                        v6.push(FWP_V6_ADDR_AND_MASK {
                            addr: addr.octets(),
                            prefixLength: length,
                        });
                        condition.fieldKey = field;
                        value.r#type = FWP_V6_ADDR_MASK;
                        value.Anonymous.v6AddrMask = v6.last_mut().unwrap();
                    }
                }
                conditions.push(condition);
            }
            let mut name: Vec<u16> = "KadooBerry Kill Switch\0".encode_utf16().collect();
            let mut filter = FWPM_FILTER0 {
                layerKey: layer,
                subLayerKey: SUBLAYER,
                numFilterConditions: conditions.len() as u32,
                filterCondition: conditions.as_mut_ptr(),
                ..Default::default()
            };
            filter.displayData.name = name.as_mut_ptr();
            filter.weight.r#type = FWP_UINT8;
            filter.weight.Anonymous.uint8 = weight;
            filter.action.r#type = if permit {
                FWP_ACTION_PERMIT
            } else {
                FWP_ACTION_BLOCK
            };
            let mut id = 0;
            check(unsafe { FwpmFilterAdd0(self.0, &filter, null_mut(), &mut id) })?;
            self.1.borrow_mut().push((id, filter.action.r#type));
            Ok(())
        }

        fn fill(&self, core: *mut FWP_BYTE_BLOB, own: *mut FWP_BYTE_BLOB) -> Result<(), String> {
            for (layer, ipv4) in [
                (FWPM_LAYER_ALE_AUTH_CONNECT_V4, true),
                (FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4, true),
                (FWPM_LAYER_ALE_AUTH_CONNECT_V6, false),
                (FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6, false),
            ] {
                let permit = |weight, matches: &[Match]| self.add(layer, weight, true, matches);
                permit(TRUSTED, &[Match::Loopback])?;
                permit(TRUSTED, &[Match::App(core)])?;
                // The app may look up the server's address while everything else is held back.
                permit(TRUSTED, &[Match::App(own), Match::RemotePort(53)])?;
                // Without DHCP, the device could lose its address during a long block.
                let dhcp = if ipv4 { 67 } else { 547 };
                permit(TRUSTED, &[Match::Protocol(17), Match::RemotePort(dhcp)])?;
                permit(
                    TRUSTED,
                    &[if ipv4 {
                        Match::Local4(TUNNEL_V4)
                    } else {
                        Match::Local6(TUNNEL_V6)
                    }],
                )?;
                // A router on the local network would pass lookups on to the provider.
                for port in [53, 853] {
                    self.add(layer, NO_DNS, false, &[Match::RemotePort(port)])?;
                }
                if ipv4 {
                    for (address, length) in LOCAL_V4 {
                        let mask = u32::MAX << (32 - length);
                        permit(LOCAL, &[Match::Remote4(u32::from_be_bytes(address), mask)])?;
                    }
                } else {
                    for (head, length) in LOCAL_V6 {
                        let address = Ipv6Addr::new(head, 0, 0, 0, 0, 0, 0, 0);
                        permit(LOCAL, &[Match::Remote6(address, length)])?;
                    }
                }
                self.add(layer, EVERYTHING, false, &[])?;
            }
            Ok(())
        }
    }

    struct AppId(*mut FWP_BYTE_BLOB);
    impl AppId {
        fn of(path: &Path) -> Result<Self, String> {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let mut blob = null_mut();
            check(unsafe { FwpmGetAppIdFromFileName0(wide.as_ptr(), &mut blob) })?;
            Ok(Self(blob))
        }
    }
    impl Drop for AppId {
        fn drop(&mut self) {
            unsafe { FwpmFreeMemory0(&mut self.0 as *mut _ as *mut *mut core::ffi::c_void) };
        }
    }

    pub fn engage(_folder: &Path, core: &Path) -> Result<Guard, String> {
        let session = FWPM_SESSION0 {
            flags: FWPM_SESSION_FLAG_DYNAMIC,
            ..Default::default()
        };
        let mut handle: HANDLE = null_mut();
        check(unsafe {
            FwpmEngineOpen0(
                std::ptr::null(),
                RPC_C_AUTHN_WINNT,
                std::ptr::null(),
                &session,
                &mut handle,
            )
        })?;
        let guard = Guard(handle, Default::default(), Default::default());
        let mut name: Vec<u16> = "KadooBerry Kill Switch\0".encode_utf16().collect();
        let mut sublayer = FWPM_SUBLAYER0 {
            subLayerKey: SUBLAYER,
            weight: u16::MAX,
            ..Default::default()
        };
        sublayer.displayData.name = name.as_mut_ptr();
        check(unsafe { FwpmSubLayerAdd0(handle, &sublayer, null_mut()) })?;
        let core = AppId::of(core)?;
        let own = AppId::of(&std::env::current_exe().map_err(|e| e.to_string())?)?;
        guard.fill(core.0, own.0)?;
        Ok(guard)
    }
}

#[cfg(not(target_os = "windows"))]
mod os {
    use super::MARK;
    use std::{
        io::{BufRead, BufReader},
        path::Path,
        process::{Child, Command, Stdio},
    };

    const MISSING: &str = "Kill Switch needs nftables. Install the nftables package and try again.";
    /// Signals are ignored, so the rules are removed even if the whole session is ending.
    const WATCH: &str = r#"trap '' HUP INT TERM
PATH="$PATH:/usr/sbin:/sbin"
export PATH
printf '%s' "$1" | nft -f - || exit 1
echo ready
cat >/dev/null
nft delete table inet kadooberry_lock"#;

    fn rules() -> String {
        // Declaring the table first makes the deletion valid when there is none yet.
        format!(
            r#"table inet kadooberry_lock
delete table inet kadooberry_lock
table inet kadooberry_lock {{
  chain local {{
    udp dport {{ 67, 547 }} accept
    meta l4proto {{ tcp, udp }} th dport {{ 53, 853 }} drop
    ip daddr {{ 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16, 224.0.0.0/4, 255.255.255.255 }} accept
    ip6 daddr {{ fe80::/10, fc00::/7, ff00::/8 }} accept
  }}
  chain output {{
    type filter hook output priority 0; policy drop;
    oifname {{ "lo", "kasrang0" }} accept
    meta mark {MARK} accept
    jump local
  }}
  chain forward {{
    type filter hook forward priority 0; policy drop;
    oifname "kasrang0" accept
    iifname "kasrang0" accept
    jump local
  }}
}}
"#
        )
    }

    pub struct Guard(Child);

    impl Drop for Guard {
        fn drop(&mut self) {
            drop(self.0.stdin.take());
            let _ = self.0.wait();
        }
    }

    pub fn supported() -> Result<(), String> {
        let found = Command::new("nft").arg("--version").output();
        // Users without root often lack sbin in PATH, while the app gets it when it runs as root.
        if found.is_ok_and(|out| out.status.success())
            || ["/usr/sbin/nft", "/sbin/nft"]
                .iter()
                .any(|p| Path::new(p).exists())
        {
            Ok(())
        } else {
            Err(MISSING.into())
        }
    }

    pub fn engage(folder: &Path, _: &Path) -> Result<Guard, String> {
        supported()?;
        let rules = rules();
        let commands = if crate::system::admin() {
            let path = std::env::var("PATH").unwrap_or_default();
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", WATCH, "kadooberry-lock", &rules])
                .env("PATH", format!("{path}:/usr/sbin:/sbin"));
            vec![cmd]
        } else {
            crate::system::elevated_sh_commands(folder, WATCH, "kadooberry-lock", &rules)?
        };
        let mut last_error = "Kill Switch could not start.".to_owned();
        let total = commands.len();
        for (index, mut cmd) in commands.into_iter().enumerate() {
            let mut child = match cmd
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(child) => child,
                Err(e) => {
                    last_error = format!("Kill Switch could not start: {e}");
                    continue;
                }
            };
            let mut line = String::new();
            let _ = BufReader::new(child.stdout.take().unwrap()).read_line(&mut line);
            if line.trim() == "ready" {
                return Ok(Guard(child));
            }
            drop(child.stdin.take());
            let out = child.wait_with_output().ok();
            let code = out.as_ref().and_then(|o| o.status.code());
            let stderr = out
                .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_owned())
                .unwrap_or_default();
            let lower = stderr.to_ascii_lowercase();
            if code == Some(126) || lower.contains("dismissed") || lower.contains("cancelled") {
                return Err("This needs administrator approval. Connection cancelled.".into());
            }
            let detail = stderr.lines().next().unwrap_or("nft failed").to_owned();
            last_error = format!("Kill Switch could not start: {detail}");
            let no_agent = code == Some(127)
                || lower.contains("no authentication agent")
                || lower.contains("not found");
            if !(no_agent && index + 1 < total) {
                break;
            }
        }
        Err(last_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::{SocketAddr, TcpStream},
        time::Duration,
    };

    /// Changes the firewall of the machine for a moment, so it only runs where asked to.
    #[test]
    fn blocks_the_internet_until_released() {
        if std::env::var_os("KADOOBERRY_TEST_LOCK").is_none() {
            return;
        }
        let internet: SocketAddr = "1.1.1.1:443".parse().unwrap();
        let connects = |to: SocketAddr| TcpStream::connect_timeout(&to, Duration::from_secs(4));
        if connects(internet).is_err() {
            eprintln!("No direct internet access here, so only local traffic is checked.");
        }
        let direct = connects(internet).is_ok();
        let local = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        // This process is not the core, so it has to be blocked like any other app.
        let lock = Lock::engage(std::path::Path::new(if cfg!(windows) {
            r"C:\Windows\System32\notepad.exe"
        } else {
            "/bin/true"
        }))
        .unwrap();
        let blocked = connects(internet).is_err();
        let loopback = connects(local.local_addr().unwrap()).is_ok();
        // Engaging again must replace the rules, as after a crash.
        drop(lock);
        assert!(blocked, "The internet was reachable while locked");
        assert!(loopback, "This device could not reach itself");
        assert_eq!(connects(internet).is_ok(), direct);
    }
}
