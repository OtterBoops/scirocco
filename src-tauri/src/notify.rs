#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
use std::process::{Command, Stdio};

use tauri::AppHandle;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
const WINDOWS_TOAST_SCRIPT: &str = r#"
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml('<toast><visual><binding template="ToastText02"><text id="1"></text><text id="2"></text></binding></visual></toast>')
$nodes = $xml.GetElementsByTagName('text')
$nodes.Item(0).AppendChild($xml.CreateTextNode($env:SCIROCCO_NOTIFY_TITLE)) | Out-Null
$nodes.Item(1).AppendChild($xml.CreateTextNode($env:SCIROCCO_NOTIFY_BODY)) | Out-Null
$toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('space.ottr.scirocco').Show($toast)
"#;

pub fn sanitize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(ch, '\r' | '\n' | '\t') {
            out.push(' ');
        } else if !ch.is_control() {
            out.push(ch);
        }
    }
    out.trim().to_string()
}

pub fn send(app: &AppHandle, title: impl Into<String>, body: impl Into<String>) {
    if !crate::config::notify_on_failover(app) {
        return;
    }

    let title = sanitize(&title.into());
    let body = sanitize(&body.into());
    if title.is_empty() && body.is_empty() {
        return;
    }

    tauri::async_runtime::spawn_blocking(move || {
        dispatch(&title, &body);
    });
}

#[cfg(windows)]
fn dispatch(title: &str, body: &str) {
    let _ = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            WINDOWS_TOAST_SCRIPT,
        ])
        .env("SCIROCCO_NOTIFY_TITLE", title)
        .env("SCIROCCO_NOTIFY_BODY", body)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "linux")]
fn dispatch(title: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["--app-name=Scirocco", "--", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "macos")]
fn dispatch(title: &str, body: &str) {
    let _ = Command::new("osascript")
        .args([
            "-e",
            "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run",
            "--",
            title,
            body,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn dispatch(_title: &str, _body: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_control_chars_and_flattens_whitespace() {
        assert_eq!(sanitize("  Hello\r\nWorld\t!\x07 "), "Hello  World !");
        assert_eq!(sanitize("Switched to Ain (stale handshake)"), "Switched to Ain (stale handshake)");
    }
}
