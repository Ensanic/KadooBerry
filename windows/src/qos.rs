//! A non-persistent Windows QoS policy bound to the running core's path.
//! The companion waits on a private pipe. Process exit closes the pipe even on crash.
use std::{
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
};

const WATCH: &str = r#"
$ErrorActionPreference='Stop'
$name='KadooBerry-'+[guid]::NewGuid().ToString('N')
$created=$false
try {
    New-NetQosPolicy -Name $name -PolicyStore ActiveStore -AppPathNameMatchCondition $env:KB_QOS_PATH -IPProtocolMatchCondition UDP -DSCPAction 40 -NetworkProfile All | Out-Null
    $created=$true
    [void][Console]::In.ReadLine()
} finally {
    if ($created) {Remove-NetQosPolicy -Name $name -PolicyStore ActiveStore -Confirm:$false}
}
"#;

pub struct Session(Child);
impl Session {
    pub fn start(path: &Path) -> Option<Self> {
        if !crate::system::admin() {
            return None;
        }
        let powershell = std::path::PathBuf::from(std::env::var_os("SystemRoot")?)
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        Command::new(powershell)
            .args(["-NoProfile", "-NonInteractive", "-Command", WATCH])
            .env("KB_QOS_PATH", path)
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
            .map(Self)
    }
    pub fn ended(&mut self) -> bool {
        self.0.try_wait().ok().flatten().is_some()
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
    }
}
