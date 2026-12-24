//! Keep the rollback data until restoration succeeds. A file lock distinguishes
//! an interrupted session from another running copy of the application.
use crate::storage;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

type Value = Option<Vec<u8>>;
type Settings = [Value; 3];

#[derive(Serialize, Deserialize)]
struct Snapshot {
    before: Settings,
    applied: Settings,
}

trait ProxySettings {
    fn read(&self, index: usize) -> io::Result<Value>;
    fn write(&self, index: usize, value: &Value) -> io::Result<()>;
    fn notify(&self) {}
    fn restore_context(&self, _applied: &Settings) -> io::Result<()> {
        Ok(())
    }
}

struct Journal {
    folder: PathBuf,
    _lock: File,
}

impl Journal {
    fn open(folder: &Path) -> io::Result<Self> {
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(folder.join("proxy.lock"))?;
        lock.try_lock().map_err(io::Error::from)?;
        Ok(Self {
            folder: folder.to_owned(),
            _lock: lock,
        })
    }

    fn file(&self) -> PathBuf {
        self.folder.join("proxy-recovery.bin")
    }

    fn restore(&self, backend: &impl ProxySettings) -> io::Result<bool> {
        let encrypted = match fs::read(self.file()) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        let data = storage::protect(&self.folder, &encrypted, false).map_err(io::Error::other)?;
        let snapshot: Snapshot = serde_json::from_slice(&data)?;
        // The endpoint is written first and restored last. If the user changed it,
        // leave their entire replacement configuration alone.
        backend.restore_context(&snapshot.applied)?;
        let same_endpoint = cfg!(target_os = "macos") || backend.read(0)? == snapshot.applied[0];
        // GNOME stores the port separately. It may still have its original
        // value if writing the new settings was interrupted after the host.
        #[cfg(target_os = "linux")]
        let same_endpoint = same_endpoint && {
            let port = backend.read(1)?;
            port == snapshot.applied[1] || port == snapshot.before[1]
        };
        if same_endpoint {
            for index in (0..3).rev() {
                if backend.read(index)? == snapshot.applied[index] {
                    backend.write(index, &snapshot.before[index])?;
                }
            }
            backend.notify();
        }
        fs::remove_file(self.file())?;
        Ok(true)
    }

    fn apply(&self, backend: &impl ProxySettings, applied: Settings) -> io::Result<()> {
        self.restore(backend)?;
        backend.restore_context(&applied)?;
        let before = [backend.read(0)?, backend.read(1)?, backend.read(2)?];
        let snapshot = Snapshot { before, applied };
        let bytes = serde_json::to_vec(&snapshot)?;
        let encrypted = storage::protect(&self.folder, &bytes, true).map_err(io::Error::other)?;
        let temp = self
            .folder
            .join(format!("proxy-{}.tmp", uuid::Uuid::new_v4()));
        let mut file = File::create_new(&temp)?;
        file.write_all(&encrypted)?;
        file.sync_all()?;
        drop(file);
        fs::rename(temp, self.file())?;
        #[cfg(unix)]
        File::open(&self.folder)?.sync_all()?;
        for (index, value) in snapshot.applied.iter().enumerate() {
            if let Err(error) = backend.write(index, value) {
                let _ = self.restore(backend);
                return Err(error);
            }
        }
        backend.notify();
        Ok(())
    }
}

pub struct SystemProxy {
    journal: Journal,
    backend: platform::Backend,
    watcher: Option<std::process::Child>,
}

impl SystemProxy {
    pub fn enable(folder: &Path, port: u16) -> io::Result<Self> {
        let journal = Journal::open(folder)?;
        let backend = platform::Backend::open()?;
        let executable = std::env::current_exe()?;
        #[cfg(not(target_os = "macos"))]
        let applied = platform::values(port);
        #[cfg(target_os = "macos")]
        let applied = backend.values(port)?;
        journal.apply(&backend, applied)?;
        // The helper's only input is EOF. Normal shutdown restores in-process.
        let mut cmd = std::process::Command::new(executable);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        let watcher = cmd
            .arg("--watch-system-proxy")
            .current_dir(folder)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .ok();
        Ok(Self {
            journal,
            backend,
            watcher,
        })
    }

    pub fn recover(folder: &Path) -> io::Result<bool> {
        if !folder.join("proxy-recovery.bin").try_exists()? {
            return Ok(false);
        }
        let journal = Journal::open(folder)?;
        journal.restore(&platform::Backend::open()?)
    }

    pub fn watch() {
        let mut byte = [0u8];
        if io::Read::read(&mut io::stdin(), &mut byte).ok() != Some(0) {
            return;
        }
        let Ok(folder) = std::env::current_dir() else {
            return;
        };
        for _ in 0..20 {
            match Self::recover(&folder) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(100))
                }
                _ => return,
            }
        }
    }
}

impl Drop for SystemProxy {
    fn drop(&mut self) {
        let _ = self.journal.restore(&self.backend);
        if let Some(mut child) = self.watcher.take() {
            if let Some(mut pipe) = child.stdin.take() {
                let _ = pipe.write_all(&[1]);
            }
            let _ = child.wait();
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use winreg::{enums::*, types::ToRegValue, RegKey, RegValue};
    const KEYS: [&str; 3] = ["ProxyServer", "ProxyOverride", "ProxyEnable"];
    pub struct Backend(RegKey);
    impl Backend {
        pub fn open() -> io::Result<Self> {
            RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(
                    r"Software\Microsoft\Windows\CurrentVersion\Internet Settings",
                    KEY_QUERY_VALUE | KEY_SET_VALUE,
                )
                .map(Self)
        }
    }
    pub fn values(port: u16) -> Settings {
        [
            Some(format!("127.0.0.1:{port}").to_reg_value().bytes),
            Some(
                "localhost;127.*;10.*;172.16.*;192.168.*;<local>"
                    .to_reg_value()
                    .bytes,
            ),
            Some(1u32.to_reg_value().bytes),
        ]
    }
    fn kind(index: usize) -> RegType {
        if index == 2 {
            REG_DWORD
        } else {
            REG_SZ
        }
    }
    impl ProxySettings for Backend {
        fn read(&self, index: usize) -> io::Result<Value> {
            match self.0.get_raw_value(KEYS[index]) {
                Ok(value) if value.vtype == kind(index) => Ok(Some(value.bytes)),
                Ok(_) => Err(io::Error::other("Unexpected proxy registry type")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e),
            }
        }
        fn write(&self, index: usize, value: &Value) -> io::Result<()> {
            match value {
                Some(bytes) => self.0.set_raw_value(
                    KEYS[index],
                    &RegValue {
                        vtype: kind(index),
                        bytes: bytes.clone(),
                    },
                ),
                None => self.0.delete_value(KEYS[index]),
            }
        }
        fn notify(&self) {
            crate::system::notify_proxy_change();
        }
    }
}

#[cfg(target_os = "macos")]
#[path = "mac_proxy.rs"]
mod platform;

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::process::Command;
    const KEYS: [(&str, &str); 3] = [
        ("org.gnome.system.proxy.http", "host"),
        ("org.gnome.system.proxy.http", "port"),
        ("org.gnome.system.proxy", "mode"),
    ];
    pub struct Backend;
    impl Backend {
        pub fn open() -> io::Result<Self> {
            Ok(Self)
        }
    }
    pub fn values(port: u16) -> Settings {
        [
            Some(b"'127.0.0.1'".to_vec()),
            Some(port.to_string().into_bytes()),
            Some(b"'manual'".to_vec()),
        ]
    }
    impl ProxySettings for Backend {
        fn read(&self, index: usize) -> io::Result<Value> {
            let (schema, key) = KEYS[index];
            let output = Command::new("gsettings")
                .args(["get", schema, key])
                .output()?;
            if !output.status.success() {
                return Err(io::Error::other("Cannot read desktop proxy"));
            }
            Ok(Some(output.stdout.trim_ascii().to_vec()))
        }
        fn write(&self, index: usize, value: &Value) -> io::Result<()> {
            let (schema, key) = KEYS[index];
            let text = std::str::from_utf8(value.as_deref().unwrap_or_default())
                .map_err(io::Error::other)?;
            if !Command::new("gsettings")
                .args(["set", schema, key, text])
                .status()?
                .success()
            {
                return Err(io::Error::other("Cannot update desktop proxy"));
            }
            Ok(())
        }
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;
    use std::cell::RefCell;
    struct Fake(RefCell<Settings>);
    impl ProxySettings for Fake {
        fn read(&self, i: usize) -> io::Result<Value> {
            Ok(self.0.borrow()[i].clone())
        }
        fn write(&self, i: usize, value: &Value) -> io::Result<()> {
            self.0.borrow_mut()[i] = value.clone();
            Ok(())
        }
    }
    #[test]
    fn interrupted_proxy_restores_only_our_changes() {
        let folder = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&folder).unwrap();
        let before = [None, Some(vec![5]), Some(vec![0])];
        let fake = Fake(RefCell::new(before.clone()));
        let applied = platform::values(8090);
        {
            let journal = (0..10)
            .find_map(|_| match Journal::open(&folder) {
                Ok(j) => Some(j),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    None
                }
                Err(e) => panic!("{e}"),
            })
            .unwrap();
            journal.apply(&fake, applied.clone()).unwrap();
            assert!(Journal::open(&folder).is_err());
        }
        let journal = (0..10)
            .find_map(|_| match Journal::open(&folder) {
                Ok(j) => Some(j),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    None
                }
                Err(e) => panic!("{e}"),
            })
            .unwrap();
        fake.write(2, &Some(vec![9])).unwrap();
        assert!(journal.restore(&fake).unwrap());
        assert_eq!(*fake.0.borrow(), [None, Some(vec![5]), Some(vec![9])]);
        assert!(!journal.restore(&fake).unwrap());
        #[cfg(not(windows))]
        {
            journal.apply(&fake, applied.clone()).unwrap();
            fake.write(1, &Some(b"8123".to_vec())).unwrap();
            let replacement = fake.0.borrow().clone();
            journal.restore(&fake).unwrap();
            assert_eq!(*fake.0.borrow(), replacement);
        }
        journal.apply(&fake, applied).unwrap();
        fake.write(0, &Some(vec![7])).unwrap();
        let replacement = fake.0.borrow().clone();
        journal.restore(&fake).unwrap();
        assert_eq!(*fake.0.borrow(), replacement);
        drop(journal);
        fs::remove_dir_all(folder).unwrap();
    }
}
