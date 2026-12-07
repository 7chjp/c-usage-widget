use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use usage_core::winfmt::{accent_hex, decode_wsl_list};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// wsl.exe がこれより長く返らなければ打ち切り、止まっているものとみなす（スリープ明けなどで固まることがある）
const WSL_TIMEOUT: Duration = Duration::from_secs(5);

/// HKCU\...\Lxss の DefaultDistribution から既定ディストリ名を引く
pub fn default_distro() -> Option<String> {
    let lxss = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Lxss")
        .ok()?;
    let guid: String = lxss.get_value("DefaultDistribution").ok()?;
    lxss.open_subkey(guid).ok()?.get_value("DistributionName").ok()
}

/// 動いているディストリの名前の一覧。`wsl.exe --list --running --quiet` は WSL を起動しない。
/// 5秒で返らなければプロセスを止めて空を返す。終了コードが 0 でなければ（動いているものがないときなど）空を返す。
/// 出力は UTF-8 に揃えるよう頼むが、UTF-16LE でも読める
pub fn running_distros() -> Vec<String> {
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["--list", "--running", "--quiet"])
        .env("WSL_UTF8", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    match output_within(cmd, WSL_TIMEOUT) {
        Some((status, out)) if status.success() => decode_wsl_list(&out),
        _ => Vec::new(),
    }
}

/// 標準出力を別のスレッドで読み、期限までに読み終えて終了すればその終了コードと出力を返す。
/// 期限を過ぎたらプロセスを止めて None を返す（読み取りのスレッドはパイプが閉じれば終わる）
fn output_within(mut cmd: Command, timeout: Duration) -> Option<(ExitStatus, Vec<u8>)> {
    let deadline = Instant::now() + timeout;
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let out = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())).ok();
    // 出力を読み終えても、終了を待つのは期限まで
    let status = out.as_ref().and_then(|_| wait_until(&mut child, deadline));
    let Some(status) = status else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    out.map(|o| (status, o))
}

fn wait_until(child: &mut std::process::Child, deadline: Instant) -> Option<ExitStatus> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => return None,
        }
    }
}

pub fn accent_color() -> Option<String> {
    let dwm = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\DWM").ok()?;
    let v: u32 = dwm.get_value("AccentColor").ok()?;
    Some(accent_hex(v))
}
