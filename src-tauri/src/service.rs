use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::wireguard::{self, PeerStats, Tools};

pub const PIPE_NAME: &str = r"\\.\pipe\scirocco-service";
pub const SERVICE_NAME: &str = "SciroccoService";
pub const SERVICE_DISPLAY: &str = "Scirocco Tunnel Service";
const MAX_IPC_LINE_BYTES: usize = 64 * 1024;

static DISPATCH_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Ping,
    Install { conf: String },
    Uninstall { name: String },
    Show { name: String },
    SetEndpoint {
        name: String,
        pubkey: String,
        endpoint: String,
    },
    SetKillSwitch {
        enabled: bool,
        #[serde(default)]
        allow_endpoint: Option<String>,
        #[serde(default)]
        allow_lan: bool,
        #[serde(default)]
        require_tunnel: bool,
    },
    KillSwitchStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<PeerStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kill_switch_active: Option<bool>,
}

impl Response {
    fn done() -> Self {
        Self {
            ok: true,
            error: None,
            stats: None,
            kill_switch_active: None,
        }
    }

    fn with_stats(stats: PeerStats) -> Self {
        Self {
            ok: true,
            error: None,
            stats: Some(stats),
            kill_switch_active: None,
        }
    }

    fn with_kill_switch(active: bool) -> Self {
        Self {
            ok: true,
            error: None,
            stats: None,
            kill_switch_active: Some(active),
        }
    }

    fn failed(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(message.into()),
            stats: None,
            kill_switch_active: None,
        }
    }

    pub fn into_result(self) -> Result<Self, String> {
        if self.ok {
            Ok(self)
        } else {
            Err(self
                .error
                .unwrap_or_else(|| "the service rejected the request".into()))
        }
    }
}

pub fn parse_request(line: &str) -> Result<Request, String> {
    serde_json::from_str(line.trim()).map_err(|e| format!("malformed request: {e}"))
}

fn validate_tunnel_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("request needs a tunnel name".into());
    }
    if trimmed != crate::config::TUNNEL_NAME {
        return Err(format!(
            "unsupported tunnel name '{trimmed}'; only '{}' is permitted",
            crate::config::TUNNEL_NAME
        ));
    }
    Ok(trimmed)
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    max_bytes: usize,
) -> std::io::Result<bool> {
    out.clear();
    let mut raw = Vec::new();
    let mut total = 0usize;
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            if raw.is_empty() {
                return Ok(false);
            }
            break;
        }
        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if total + take > max_bytes {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "IPC request line exceeded maximum length",
                ));
            }
            raw.extend_from_slice(&buf[..take]);
            reader.consume(take);
            break;
        }
        let len = buf.len();
        if total + len > max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "IPC request line exceeded maximum length",
            ));
        }
        raw.extend_from_slice(buf);
        total += len;
        reader.consume(len);
    }
    let text = String::from_utf8(raw)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    *out = text;
    Ok(true)
}

pub fn dispatch(request: Request, tools: &Tools) -> Response {
    match request {
        Request::Ping => Response::done(),
        Request::Install { conf } => {
            let _guard = DISPATCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let trimmed = conf.trim();
            if trimmed.is_empty() {
                return Response::failed("install needs a config path");
            }
            let path = Path::new(trimmed);
            let body = match std::fs::read_to_string(path) {
                Ok(body) => body,
                Err(e) => {
                    return Response::failed(format!(
                        "Could not read runtime config {}: {e}",
                        path.display()
                    ));
                }
            };
            if let Err(e) = wireguard::validate_conf_text(&body) {
                return Response::failed(e);
            }
            match wireguard::install(tools, path) {
                Ok(()) => Response::done(),
                Err(e) => Response::failed(e),
            }
        }
        Request::Uninstall { name } => {
            let _guard = DISPATCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let name = match validate_tunnel_name(&name) {
                Ok(n) => n,
                Err(e) => return Response::failed(e),
            };
            match wireguard::uninstall(tools, name) {
                Ok(()) => Response::done(),
                Err(e) => Response::failed(e),
            }
        }
        Request::Show { name } => {
            let name = match validate_tunnel_name(&name) {
                Ok(n) => n,
                Err(e) => return Response::failed(e),
            };
            match wireguard::show(tools, name) {
                Ok(stats) => Response::with_stats(stats),
                Err(e) => Response::failed(e),
            }
        }
        Request::SetEndpoint {
            name,
            pubkey,
            endpoint,
        } => {
            let _guard = DISPATCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let name = match validate_tunnel_name(&name) {
                Ok(n) => n,
                Err(e) => return Response::failed(e),
            };
            if pubkey.trim().is_empty() {
                return Response::failed("set_endpoint needs a tunnel name and a peer key");
            }
            let endpoint = match crate::config::validate_endpoint(&endpoint) {
                Ok(value) => value,
                Err(e) => return Response::failed(e),
            };
            match wireguard::set_endpoint(tools, name, pubkey.trim(), &endpoint) {
                Ok(()) => Response::done(),
                Err(e) => Response::failed(e),
            }
        }
        Request::SetKillSwitch {
            enabled,
            allow_endpoint,
            allow_lan,
            require_tunnel,
        } => {
            let _guard = DISPATCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            match crate::killswitch::set_with_options(
                enabled,
                allow_endpoint.as_deref(),
                allow_lan,
                require_tunnel,
            ) {
                Ok(()) => Response::done(),
                Err(e) => Response::failed(e),
            }
        }
        Request::KillSwitchStatus => Response::with_kill_switch(crate::killswitch::is_active()),
    }
}

pub fn handle_line(line: &str, tools: &Tools) -> String {
    let response = match parse_request(line) {
        Ok(request) => dispatch(request, tools),
        Err(err) => Response::failed(err),
    };
    serde_json::to_string(&response).unwrap_or_else(|_| r#"{"ok":false}"#.into())
}

pub fn tools_next_to(exe_dir: &Path) -> Tools {
    Tools::resolve(Some(exe_dir))
}

pub fn service_exe_near(exe_dir: &Path) -> Option<PathBuf> {
    let bin = if cfg!(windows) {
        "scirocco-service.exe"
    } else {
        "scirocco-service"
    };
    let candidate = exe_dir.join(bin);
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::{FromRawHandle, RawHandle};
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
        PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows_sys::Win32::System::Services::{
        RegisterServiceCtrlHandlerExW, SetServiceStatus, StartServiceCtrlDispatcherW,
        SERVICE_ACCEPT_STOP, SERVICE_CONTROL_STOP, SERVICE_RUNNING, SERVICE_STATUS,
        SERVICE_STATUS_HANDLE, SERVICE_STOP_PENDING, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW,
        SERVICE_WIN32_OWN_PROCESS,
    };

    use super::{Request, Response, PIPE_NAME, SERVICE_NAME};
    use crate::wireguard::Tools;

    const SD_DACL: &str = "D:(A;;GRGW;;;AU)";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    static STATUS_HANDLE: AtomicIsize = AtomicIsize::new(0);

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn call(request: &Request) -> Result<Response, String> {
        let payload = serde_json::to_string(request).map_err(|e| e.to_string())?;
        let mut last_error = String::from("service unavailable");

        for attempt in 0..3 {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(PIPE_NAME)
            {
                Ok(mut pipe) => {
                    pipe.write_all(payload.as_bytes())
                        .and_then(|_| pipe.write_all(b"\n"))
                        .and_then(|_| pipe.flush())
                        .map_err(|e| format!("service write failed: {e}"))?;

                    let mut reader = BufReader::new(pipe);
                    let mut line = String::new();
                    reader
                        .read_line(&mut line)
                        .map_err(|e| format!("service read failed: {e}"))?;

                    if line.trim().is_empty() {
                        return Err("the service closed the connection without answering".into());
                    }
                    return serde_json::from_str(line.trim())
                        .map_err(|e| format!("the service sent an unreadable reply: {e}"));
                }
                Err(err) => {
                    last_error = err.to_string();
                    let busy = err.raw_os_error() == Some(231);
                    if !busy || attempt == 2 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
        }

        Err(last_error)
    }

    unsafe fn create_instance() -> Option<HANDLE> {
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let mut size = 0u32;
        let sddl = wide(SD_DACL);
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            &mut size,
        ) == 0
        {
            return None;
        }

        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };

        let name = wide(PIPE_NAME);
        let handle = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            &attributes,
        );

        LocalFree(descriptor);
        if handle == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(handle)
        }
    }

    unsafe fn serve_connection(handle: HANDLE, tools: &Tools) {
        let mut file = std::fs::File::from_raw_handle(handle as RawHandle);
        let mut reader = match file.try_clone() {
            Ok(clone) => BufReader::new(clone),
            Err(_) => return,
        };

        let mut line = String::new();
        while super::read_bounded_line(&mut reader, &mut line, super::MAX_IPC_LINE_BYTES)
            .unwrap_or(false)
        {
            let answer = {
                let trimmed = line.trim_end_matches(['\r', '\n']);
                if trimmed.is_empty() {
                    line.clear();
                    continue;
                }
                super::handle_line(trimmed, tools)
            };

            let wrote = file
                .write_all(answer.as_bytes())
                .and_then(|_| file.write_all(b"\n"))
                .and_then(|_| file.flush())
                .is_ok();
            line.clear();
            if !wrote {
                break;
            }
        }

        DisconnectNamedPipe(handle);
    }

    pub fn serve_forever(tools: Tools) {
        let shared = Arc::new(tools);
        loop {
            let handle = unsafe { create_instance() };
            match handle {
                Some(handle) => {
                    let connected = unsafe {
                        ConnectNamedPipe(handle, std::ptr::null_mut()) != 0
                            || GetLastError() == ERROR_PIPE_CONNECTED
                    };
                    if !connected {
                        unsafe {
                            CloseHandle(handle);
                        }
                        continue;
                    }
                    let tools = Arc::clone(&shared);
                    let raw = handle as usize;
                    std::thread::spawn(move || unsafe {
                        serve_connection(raw as HANDLE, &tools)
                    });
                }
                None => std::thread::sleep(Duration::from_millis(250)),
            }
        }
    }

    unsafe fn report(state: u32) {
        let raw = STATUS_HANDLE.load(Ordering::SeqCst);
        if raw == 0 {
            return;
        }
        let status = SERVICE_STATUS {
            dwServiceType: SERVICE_WIN32_OWN_PROCESS,
            dwCurrentState: state,
            dwControlsAccepted: if state == SERVICE_RUNNING {
                SERVICE_ACCEPT_STOP
            } else {
                0
            },
            dwWin32ExitCode: 0,
            dwServiceSpecificExitCode: 0,
            dwCheckPoint: 0,
            dwWaitHint: 0,
        };
        SetServiceStatus(raw as SERVICE_STATUS_HANDLE, &status);
    }

    unsafe extern "system" fn control_handler(
        control: u32,
        _event: u32,
        _data: *mut c_void,
        _context: *mut c_void,
    ) -> u32 {
        if control == SERVICE_CONTROL_STOP {
            report(SERVICE_STOP_PENDING);
            let _ = crate::killswitch::clear();
            report(SERVICE_STOPPED);
            std::process::exit(0);
        }
        0
    }

    unsafe extern "system" fn service_main(_argc: u32, _argv: *mut windows_sys::core::PWSTR) {
        let name = wide(SERVICE_NAME);
        let handle = RegisterServiceCtrlHandlerExW(
            name.as_ptr(),
            Some(control_handler),
            std::ptr::null(),
        );
        STATUS_HANDLE.store(handle as isize, Ordering::SeqCst);
        report(SERVICE_RUNNING);

        let tools = super::tools_next_to(
            &std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_default(),
        );
        serve_forever(tools);
    }

    pub fn run_as_service() {
        let name = wide(SERVICE_NAME);
        let table = [
            SERVICE_TABLE_ENTRYW {
                lpServiceName: name.as_ptr() as *mut u16,
                lpServiceProc: Some(service_main),
            },
            SERVICE_TABLE_ENTRYW {
                lpServiceName: std::ptr::null_mut(),
                lpServiceProc: None,
            },
        ];

        let dispatched = unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
        if dispatched == 0 {
            let tools = super::tools_next_to(
                &std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                    .unwrap_or_default(),
            );
            eprintln!("not started by the service control manager, serving in the foreground");
            serve_forever(tools);
        }
    }

    fn sc(args: &[&str]) -> Result<String, String> {
        let output = Command::new("sc.exe")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("could not run sc.exe: {e}"))?;
        let text = String::from_utf8_lossy(&output.stdout).to_string();
        if output.status.success() {
            Ok(text)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(if stderr.is_empty() { text } else { stderr })
        }
    }

    fn service_exists() -> bool {
        sc(&["query", SERVICE_NAME]).is_ok()
    }

    fn wait_for_state(state: &str, attempts: u32) -> bool {
        for _ in 0..attempts {
            if let Ok(text) = sc(&["query", SERVICE_NAME]) {
                if text.contains(state) {
                    return true;
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        false
    }

    fn wait_for_delete(attempts: u32) -> bool {
        for _ in 0..attempts {
            if sc(&["query", SERVICE_NAME]).is_err() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        false
    }

    fn sc_retry(args: &[&str], attempts: u32) -> Result<String, String> {
        let mut last = String::from("sc.exe failed");

        for attempt in 0..attempts {
            match sc(args) {
                Ok(text) => return Ok(text),
                Err(err) => {
                    let marked = err.contains("1072")
                        || err.to_ascii_lowercase().contains("marked for deletion");
                    last = err;
                    if !marked || attempt + 1 == attempts {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        }

        Err(last)
    }

    fn already_running(err: &str) -> bool {
        err.contains("1056") || err.to_ascii_lowercase().contains("already")
    }

    pub fn install_self() -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("cannot locate the service binary: {e}"))?;
        let binary = format!("\"{}\"", exe.display());

        if service_exists() {
            let _ = sc(&["stop", SERVICE_NAME]);
            wait_for_state("STOPPED", 20);
            sc_retry(
                &[
                    "config",
                    SERVICE_NAME,
                    "binPath=",
                    &binary,
                    "start=",
                    "auto",
                    "DisplayName=",
                    super::SERVICE_DISPLAY,
                ],
                6,
            )?;
        } else {
            let _ = sc(&["delete", SERVICE_NAME]);
            wait_for_delete(10);
            sc_retry(
                &[
                    "create",
                    SERVICE_NAME,
                    "binPath=",
                    &binary,
                    "start=",
                    "auto",
                    "DisplayName=",
                    super::SERVICE_DISPLAY,
                ],
                6,
            )?;
        }

        let _ = sc(&[
            "description",
            SERVICE_NAME,
            "Runs WireGuard tunnels for Scirocco without UAC prompts.",
        ]);

        match sc_retry(&["start", SERVICE_NAME], 6) {
            Ok(_) => Ok(()),
            Err(err) if already_running(&err) => Ok(()),
            Err(err) => Err(err),
        }
    }

    pub fn uninstall_self() -> Result<(), String> {
        let _ = sc(&["stop", SERVICE_NAME]);
        wait_for_state("STOPPED", 20);
        sc_retry(&["delete", SERVICE_NAME], 6).map(|_| ())
    }

    pub fn start_self() -> Result<(), String> {
        match sc_retry(&["start", SERVICE_NAME], 6) {
            Ok(_) => Ok(()),
            Err(err) if already_running(&err) => Ok(()),
            Err(err) => Err(err),
        }
    }

    fn already_stopped(err: &str) -> bool {
        err.contains("1062") || err.to_ascii_lowercase().contains("has not been started")
    }

    pub fn stop_self() -> Result<(), String> {
        match sc(&["stop", SERVICE_NAME]) {
            Ok(_) => {}
            Err(err) if already_stopped(&err) => return Ok(()),
            Err(err) => return Err(err),
        }
        if !wait_for_state("STOPPED", 20) {
            return Err(format!("{SERVICE_NAME} did not stop in time"));
        }
        Ok(())
    }

    pub fn restart_self() -> Result<(), String> {
        stop_self()?;
        start_self()
    }

    pub fn elevate(exe_dir: &Path, flag: &str) -> Result<(), String> {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;

        let service = super::service_exe_near(exe_dir)
            .ok_or_else(|| "scirocco-service.exe was not found next to the application".to_string())?;
        let operation = wide("runas");
        let file = wide(&service.display().to_string());
        let params = wide(flag);

        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                0,
            )
        };

        if result as isize <= 32 {
            return Err("The elevation prompt was cancelled or blocked.".into());
        }
        Ok(())
    }
}

#[cfg(windows)]
pub use win::{
    call, elevate, install_self, restart_self, run_as_service, serve_forever, start_self, stop_self,
    uninstall_self,
};

#[cfg(windows)]
pub fn ping() -> bool {
    matches!(call(&Request::Ping), Ok(response) if response.ok)
}

#[cfg(windows)]
pub fn entry() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|arg| arg == flag);

    if has("--install") {
        match install_self() {
            Ok(()) => println!("{SERVICE_NAME} installed and started"),
            Err(err) => {
                eprintln!("install failed: {err}");
                std::process::exit(1);
            }
        }
        return;
    }

    if has("--uninstall") {
        match uninstall_self() {
            Ok(()) => println!("{SERVICE_NAME} removed"),
            Err(err) => {
                eprintln!("uninstall failed: {err}");
                std::process::exit(1);
            }
        }
        return;
    }

    if has("--start") || has("--stop") || has("--restart") {
        let result = if has("--start") {
            start_self()
        } else if has("--stop") {
            stop_self()
        } else {
            restart_self()
        };
        match result {
            Ok(()) => println!("{SERVICE_NAME} updated"),
            Err(err) => {
                eprintln!("service control failed: {err}");
                std::process::exit(1);
            }
        }
        return;
    }

    if has("--ping") {
        if ping() {
            println!("ok");
        } else {
            eprintln!("service is not answering on {PIPE_NAME}");
            std::process::exit(1);
        }
        return;
    }

    if has("--unlock") {
        let result = if ping() {
            call(&Request::SetKillSwitch {
                enabled: false,
                allow_endpoint: None,
                allow_lan: false,
                require_tunnel: false,
            })
            .and_then(|resp| resp.into_result())
            .map(|_| ())
        } else {
            crate::killswitch::clear()
        };
        match result {
            Ok(()) => println!("kill switch cleared"),
            Err(err) => {
                eprintln!("unlock failed: {err}");
                std::process::exit(1);
            }
        }
        return;
    }

    if has("--console") {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_default();
        eprintln!("serving {PIPE_NAME} in the foreground");
        serve_forever(tools_next_to(&dir));
        return;
    }

    run_as_service();
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn ping() -> bool {
    false
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn call(_request: &Request) -> Result<Response, String> {
    Err("the background service is only available on Windows".into())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn entry() {
    eprintln!("the Scirocco background service runs on Windows only");
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn install_self() -> Result<(), String> {
    Err("Windows only".into())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn uninstall_self() -> Result<(), String> {
    Err("Windows only".into())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn start_self() -> Result<(), String> {
    Err("Windows only".into())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn stop_self() -> Result<(), String> {
    Err("Windows only".into())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn restart_self() -> Result<(), String> {
    Err("Windows only".into())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn elevate(_exe_dir: &Path, _flag: &str) -> Result<(), String> {
    Err("Windows only".into())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn run_as_service() {}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn serve_forever(_tools: Tools) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_request_shape() {
        assert_eq!(parse_request(r#"{"op":"ping"}"#).unwrap(), Request::Ping);
        assert_eq!(
            parse_request(r#"{"op":"install","conf":"C:\\tunnel.conf"}"#).unwrap(),
            Request::Install {
                conf: "C:\\tunnel.conf".into()
            }
        );
        assert_eq!(
            parse_request(r#"{"op":"uninstall","name":"scirocco"}"#).unwrap(),
            Request::Uninstall {
                name: "scirocco".into()
            }
        );
        assert_eq!(
            parse_request(r#"{"op":"show","name":"scirocco"}"#).unwrap(),
            Request::Show {
                name: "scirocco".into()
            }
        );
        assert_eq!(
            parse_request(
                r#"{"op":"set_endpoint","name":"scirocco","pubkey":"abc=","endpoint":"1.2.3.4:1637"}"#
            )
            .unwrap(),
            Request::SetEndpoint {
                name: "scirocco".into(),
                pubkey: "abc=".into(),
                endpoint: "1.2.3.4:1637".into(),
            }
        );
        assert_eq!(
            parse_request(
                r#"{"op":"set_kill_switch","enabled":true,"allow_endpoint":"1.2.3.4:1637","allow_lan":true}"#
            )
            .unwrap(),
            Request::SetKillSwitch {
                enabled: true,
                allow_endpoint: Some("1.2.3.4:1637".into()),
                allow_lan: true,
                require_tunnel: false,
            }
        );
        assert_eq!(
            parse_request(r#"{"op":"set_kill_switch","enabled":false}"#).unwrap(),
            Request::SetKillSwitch {
                enabled: false,
                allow_endpoint: None,
                allow_lan: false,
                require_tunnel: false,
            }
        );
        assert_eq!(
            parse_request(r#"{"op":"kill_switch_status"}"#).unwrap(),
            Request::KillSwitchStatus
        );
    }

    #[test]
    fn rejects_unknown_ops() {
        assert!(parse_request(r#"{"op":"dance"}"#).is_err());
        assert!(parse_request("not json").is_err());
        assert!(parse_request("").is_err());
    }

    #[test]
    fn ping_answers_on_a_line() {
        let tools = Tools::default();
        let line = handle_line(r#"{"op":"ping"}"#, &tools);
        assert_eq!(line, r#"{"ok":true}"#);
        assert!(serde_json::from_str::<Response>(&line).unwrap().ok);
    }

    #[test]
    fn bad_line_still_answers() {
        let tools = Tools::default();
        let line = handle_line("garbage", &tools);
        let parsed: Response = serde_json::from_str(&line).unwrap();
        assert!(!parsed.ok);
        assert!(parsed.error.unwrap().contains("malformed request"));
    }

    #[test]
    fn empty_fields_are_refused_without_touching_the_os() {
        let tools = Tools::default();
        let parsed: Response =
            serde_json::from_str(&handle_line(r#"{"op":"install","conf":"  "}"#, &tools)).unwrap();
        assert!(!parsed.ok);
        assert!(parsed.error.unwrap().contains("config path"));

        let parsed: Response =
            serde_json::from_str(&handle_line(r#"{"op":"show","name":""}"#, &tools)).unwrap();
        assert!(!parsed.ok);

        let parsed: Response = serde_json::from_str(&handle_line(
            r#"{"op":"set_endpoint","name":"","pubkey":"abc","endpoint":"1.2.3.4:1637"}"#,
            &tools,
        ))
        .unwrap();
        assert!(!parsed.ok);

        let parsed: Response = serde_json::from_str(&handle_line(
            r#"{"op":"set_endpoint","name":"scirocco","pubkey":"abc","endpoint":"nowhere"}"#,
            &tools,
        ))
        .unwrap();
        assert!(!parsed.ok);
    }

    #[test]
    fn responses_omit_absent_fields() {
        let json = serde_json::to_string(&Response::done()).unwrap();
        assert_eq!(json, r#"{"ok":true}"#);

        let with_stats = serde_json::to_string(&Response::with_stats(PeerStats {
            endpoint: Some("1.2.3.4:1637".into()),
            handshake_epoch: Some(7),
            rx_bytes: 2,
            tx_bytes: 3,
        }))
        .unwrap();
        assert!(with_stats.contains(r#""endpoint":"1.2.3.4:1637""#));
        assert!(with_stats.contains(r#""handshake_epoch":7"#));
        assert!(with_stats.contains(r#""rx_bytes":2"#));

        let with_ks = serde_json::to_string(&Response::with_kill_switch(true)).unwrap();
        assert_eq!(with_ks, r#"{"ok":true,"kill_switch_active":true}"#);
    }

    #[test]
    fn into_result_surfaces_the_error() {
        let err = Response::failed("nope").into_result().unwrap_err();
        assert_eq!(err, "nope");
    }

    #[test]
    fn rejects_non_scirocco_tunnel_names() {
        let tools = Tools::default();
        for req in [
            r#"{"op":"uninstall","name":"other-vpn"}"#,
            r#"{"op":"show","name":"wg0"}"#,
            r#"{"op":"set_endpoint","name":"wg0","pubkey":"abc","endpoint":"1.2.3.4:1637"}"#,
        ] {
            let parsed: Response = serde_json::from_str(&handle_line(req, &tools)).unwrap();
            assert!(!parsed.ok, "should reject {req}");
            assert!(
                parsed.error.unwrap().contains("unsupported tunnel name"),
                "unexpected error for {req}"
            );
        }
    }

    #[test]
    fn install_fails_closed_on_missing_or_malicious_conf() {
        let tools = Tools::default();
        let missing = std::env::temp_dir().join(format!(
            "scirocco-nonexistent-{}.conf",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&missing);
        let req = serde_json::to_string(&Request::Install {
            conf: missing.display().to_string(),
        })
        .unwrap();
        let parsed: Response = serde_json::from_str(&handle_line(&req, &tools)).unwrap();
        assert!(!parsed.ok);
        assert!(parsed.error.unwrap().contains("Could not read runtime config"));

        let bad_conf = std::env::temp_dir().join(format!(
            "scirocco-malicious-{}.conf",
            std::process::id()
        ));
        std::fs::write(
            &bad_conf,
            "[Interface]\nAddress = 10.0.0.2/32\nPrivateKey = priv\nPostUp = calc.exe\n\n[Peer]\nPublicKey = pub\n",
        )
        .unwrap();
        let req = serde_json::to_string(&Request::Install {
            conf: bad_conf.display().to_string(),
        })
        .unwrap();
        let parsed: Response = serde_json::from_str(&handle_line(&req, &tools)).unwrap();
        let _ = std::fs::remove_file(&bad_conf);
        assert!(!parsed.ok);
        assert!(parsed.error.unwrap().contains("Disallowed WireGuard config key"));
    }

    #[test]
    fn read_bounded_line_rejects_oversized_lines() {
        let ok_data = b"hello\n";
        let mut cursor = std::io::Cursor::new(ok_data.as_slice());
        let mut buf = String::new();
        assert!(read_bounded_line(&mut cursor, &mut buf, 16).unwrap());
        assert_eq!(buf, "hello\n");
        assert!(!read_bounded_line(&mut cursor, &mut buf, 16).unwrap());

        let oversized = vec![b'a'; 32];
        let mut cursor = std::io::Cursor::new(oversized.as_slice());
        let err = read_bounded_line(&mut cursor, &mut buf, 16).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    }
}

#[cfg(target_os = "linux")]
pub const SOCKET_PATH: &str = "/run/scirocco/service.sock";
#[cfg(target_os = "linux")]
pub const ALLOWED_UID_PATH: &str = "/etc/scirocco/allowed-uid";
#[cfg(target_os = "linux")]
pub const UNIT_NAME: &str = "scirocco.service";
#[cfg(target_os = "linux")]
pub const UNIT_PATH: &str = "/etc/systemd/system/scirocco.service";

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::CString;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::io::AsRawFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Command;

    use super::{
        Request, Response, ALLOWED_UID_PATH, SERVICE_DISPLAY, SOCKET_PATH, UNIT_NAME, UNIT_PATH,
    };
    use crate::wireguard::Tools;

    const SOL_SOCKET: i32 = 1;
    const SO_PEERCRED: i32 = 17;

    #[repr(C)]
    struct UCred {
        pid: i32,
        uid: u32,
        gid: u32,
    }

    extern "C" {
        fn getsockopt(
            fd: i32,
            level: i32,
            optname: i32,
            optval: *mut std::ffi::c_void,
            optlen: *mut u32,
        ) -> i32;
        fn chown(path: *const std::os::raw::c_char, owner: u32, group: u32) -> i32;
    }

    fn peer_uid(stream: &UnixStream) -> Option<u32> {
        let mut cred = UCred {
            pid: 0,
            uid: u32::MAX,
            gid: u32::MAX,
        };
        let mut len = std::mem::size_of::<UCred>() as u32;
        let rc = unsafe {
            getsockopt(
                stream.as_raw_fd(),
                SOL_SOCKET,
                SO_PEERCRED,
                (&mut cred as *mut UCred).cast(),
                &mut len,
            )
        };
        (rc == 0).then_some(cred.uid)
    }

    fn load_allowed_uid() -> Option<u32> {
        std::fs::read_to_string(ALLOWED_UID_PATH)
            .ok()?
            .trim()
            .parse::<u32>()
            .ok()
    }

    fn record_allowed_uid_from_env() {
        let uid = std::env::var("PKEXEC_UID")
            .ok()
            .or_else(|| std::env::var("SUDO_UID").ok())
            .and_then(|v| v.trim().parse::<u32>().ok());
        let Some(uid) = uid else { return };
        let path = Path::new(ALLOWED_UID_PATH);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o755));
        }
        if std::fs::write(path, format!("{uid}\n")).is_ok() {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644));
        }
    }

    fn chown_socket(socket: &Path, uid: u32) {
        if let Ok(c_path) = CString::new(socket.as_os_str().as_bytes()) {
            unsafe {
                chown(c_path.as_ptr(), uid, 0);
            }
        }
    }

    pub fn call(request: &Request) -> Result<Response, String> {
        let payload = serde_json::to_string(request).map_err(|e| e.to_string())?;
        let mut stream = UnixStream::connect(SOCKET_PATH)
            .map_err(|e| format!("service unavailable: {e}"))?;

        stream
            .write_all(payload.as_bytes())
            .and_then(|_| stream.write_all(b"\n"))
            .and_then(|_| stream.flush())
            .map_err(|e| format!("service write failed: {e}"))?;

        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("service read failed: {e}"))?;

        if line.trim().is_empty() {
            return Err("the service closed the connection without answering".into());
        }
        serde_json::from_str(line.trim())
            .map_err(|e| format!("the service sent an unreadable reply: {e}"))
    }

    pub fn serve_forever(tools: Tools) {
        let socket = Path::new(SOCKET_PATH);
        if let Some(parent) = socket.parent() {
            let _ = std::fs::create_dir_all(parent);
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o755));
        }
        let _ = std::fs::remove_file(socket);

        let listener = match UnixListener::bind(socket) {
            Ok(listener) => listener,
            Err(err) => {
                eprintln!("cannot bind {SOCKET_PATH}: {err}");
                return;
            }
        };
        let allowed_uid = load_allowed_uid();
        if let Some(uid) = allowed_uid {
            chown_socket(socket, uid);
            let _ = std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600));
        } else {
            let _ = std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600));
        }

        let tools = std::sync::Arc::new(tools);
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            match peer_uid(&stream) {
                Some(0) => {}
                Some(uid) if allowed_uid == Some(uid) => {}
                _ => continue,
            }
            let tools = std::sync::Arc::clone(&tools);
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
                let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(30)));
                let mut writer = match stream.try_clone() {
                    Ok(clone) => clone,
                    Err(_) => return,
                };
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                while super::read_bounded_line(&mut reader, &mut line, super::MAX_IPC_LINE_BYTES)
                    .unwrap_or(false)
                {
                    let trimmed = line.trim_end_matches(['\r', '\n']);
                    if trimmed.is_empty() {
                        line.clear();
                        continue;
                    }
                    let answer = super::handle_line(trimmed, &tools);
                    let ok = writer
                        .write_all(answer.as_bytes())
                        .and_then(|_| writer.write_all(b"\n"))
                        .and_then(|_| writer.flush())
                        .is_ok();
                    line.clear();
                    if !ok {
                        break;
                    }
                }
            });
        }
    }

    fn systemctl(args: &[&str]) -> Result<String, String> {
        let output = Command::new("systemctl")
            .args(args)
            .output()
            .map_err(|e| format!("could not run systemctl: {e}"))?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if output.status.success() {
            Ok(text)
        } else {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(if err.is_empty() { text } else { err })
        }
    }

    pub fn install_self() -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("cannot locate the service binary: {e}"))?;

        record_allowed_uid_from_env();

        let unit = format!(
            "[Unit]\nDescription={SERVICE_DISPLAY}\nAfter=network-online.target\nWants=network-online.target\n\n\
             [Service]\nType=simple\nExecStart={}\nExecStopPost=-{} --unlock\nRestart=on-failure\nRestartSec=2\n\n\
             [Install]\nWantedBy=multi-user.target\n",
            exe.display(),
            exe.display()
        );

        std::fs::write(UNIT_PATH, unit)
            .map_err(|e| format!("cannot write {UNIT_PATH}: {e} (run with sudo)"))?;
        systemctl(&["daemon-reload"])?;
        systemctl(&["enable", "--now", UNIT_NAME])?;
        Ok(())
    }

    pub fn uninstall_self() -> Result<(), String> {
        let _ = systemctl(&["disable", "--now", UNIT_NAME]);
        let _ = crate::killswitch::clear();
        let _ = std::fs::remove_file(UNIT_PATH);
        let _ = systemctl(&["daemon-reload"]);
        let _ = std::fs::remove_file(SOCKET_PATH);
        Ok(())
    }

    pub fn run_as_service() {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
            .unwrap_or_default();
        serve_forever(super::tools_next_to(&dir));
    }

    pub fn start_self() -> Result<(), String> {
        systemctl(&["start", UNIT_NAME]).map(|_| ())
    }

    pub fn stop_self() -> Result<(), String> {
        let res = systemctl(&["stop", UNIT_NAME]).map(|_| ());
        let _ = crate::killswitch::clear();
        res
    }

    pub fn restart_self() -> Result<(), String> {
        systemctl(&["restart", UNIT_NAME]).map(|_| ())
    }

    pub fn elevate(exe_dir: &Path, flag: &str) -> Result<(), String> {
        let service = super::service_exe_near(exe_dir).ok_or_else(|| {
            "scirocco-service was not found next to the application".to_string()
        })?;
        let status = Command::new("pkexec")
            .arg(&service)
            .arg(flag)
            .status()
            .map_err(|e| format!("could not launch pkexec: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("The authentication prompt was cancelled.".into())
        }
    }

    pub fn ping() -> bool {
        matches!(call(&Request::Ping), Ok(response) if response.ok)
    }

    pub fn entry() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let has = |flag: &str| args.iter().any(|arg| arg == flag);

        if has("--install") {
            match install_self() {
                Ok(()) => println!("{UNIT_NAME} installed and started"),
                Err(err) => {
                    eprintln!("install failed: {err}");
                    std::process::exit(1);
                }
            }
            return;
        }
        if has("--uninstall") {
            match uninstall_self() {
                Ok(()) => println!("{UNIT_NAME} removed"),
                Err(err) => {
                    eprintln!("uninstall failed: {err}");
                    std::process::exit(1);
                }
            }
            return;
        }
        if has("--start") || has("--stop") || has("--restart") {
            let result = if has("--start") {
                start_self()
            } else if has("--stop") {
                stop_self()
            } else {
                restart_self()
            };
            match result {
                Ok(()) => println!("{UNIT_NAME} updated"),
                Err(err) => {
                    eprintln!("service control failed: {err}");
                    std::process::exit(1);
                }
            }
            return;
        }
        if has("--ping") {
            if ping() {
                println!("ok");
            } else {
                eprintln!("service is not answering on {SOCKET_PATH}");
                std::process::exit(1);
            }
            return;
        }
        if has("--unlock") {
            match crate::killswitch::clear() {
                Ok(()) => println!("kill switch cleared"),
                Err(err) => {
                    eprintln!("unlock failed: {err}");
                    std::process::exit(1);
                }
            }
            return;
        }
        run_as_service();
    }
}

#[cfg(target_os = "linux")]
pub use linux::{
    call, elevate, entry, install_self, ping, restart_self, run_as_service, serve_forever,
    start_self, stop_self, uninstall_self,
};
