use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PeerStats {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    pub handshake_epoch: Option<u64>,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub wireguard: Option<PathBuf>,
    pub wg: Option<PathBuf>,
    pub wg_quick: Option<PathBuf>,
}

impl Tools {
    pub fn resolve(root: Option<&Path>) -> Self {
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Some(root) = root {
            roots.push(root.join("resources"));
            roots.push(root.to_path_buf());
        }
        if cfg!(debug_assertions) {
            roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
        }

        let (wireguard, wg) = if cfg!(windows) {
            let wireguard =
                first_existing(&roots, "wireguard.exe").or_else(|| program_files("wireguard.exe"));
            let wg = wireguard
                .as_deref()
                .and_then(|host| host.parent().map(|dir| dir.join("wg.exe")))
                .filter(|candidate| candidate.is_file())
                .or_else(|| first_existing(&roots, "wg.exe"))
                .or_else(|| program_files("wg.exe"));
            (wireguard, wg)
        } else {
            let wg = first_existing(&roots, "wg").or_else(|| search_path("wg"));
            (None, wg)
        };

        let wg_quick = first_existing(&roots, "wg-quick").or_else(|| search_path("wg-quick"));

        Self {
            wireguard,
            wg,
            wg_quick,
        }
    }
}

pub fn first_existing(roots: &[PathBuf], binary: &str) -> Option<PathBuf> {
    roots
        .iter()
        .map(|root| root.join(binary))
        .find(|candidate| candidate.is_file())
}

#[cfg(not(windows))]
fn program_files(binary: &str) -> Option<PathBuf> {
    search_path(binary)
}

#[cfg(windows)]
fn program_files(binary: &str) -> Option<PathBuf> {
    for key in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(key) {
            let candidate = PathBuf::from(root).join("WireGuard").join(binary);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    search_path(binary)
}

fn search_path(binary: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|dir| dir.join(binary))
        .find(|candidate| candidate.is_file())
}

fn command(exe: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn run(exe: &Path, args: &[&str]) -> Result<String, String> {
    let output = command(exe)
        .args(args)
        .output()
        .map_err(|e| format!("Could not start {}: {e}", exe.display()))?;

    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).to_string());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let detail = if !stderr.is_empty() { stderr } else { stdout };
    Err(if detail.is_empty() {
        format!("{} exited with {}", exe.display(), output.status)
    } else {
        detail
    })
}

pub fn validate_conf_text(text: &str) -> Result<(), String> {
    let mut section = String::new();
    let mut has_private_key = false;
    let mut has_address = false;
    let mut has_public_key = false;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.chars().any(char::is_control) {
            return Err("WireGuard config contains invalid control characters".into());
        }
        if line.starts_with('[') && line.ends_with(']') {
            let next = line.to_ascii_lowercase();
            match next.as_str() {
                "[interface]" | "[peer]" => section = next,
                _ => {
                    return Err(format!("Unsupported WireGuard config section: {line}"));
                }
            }
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("Malformed WireGuard config line: {line}"));
        };
        let key_lc = key.trim().to_ascii_lowercase();
        let value = value.trim();
        if value.is_empty() {
            return Err(format!("Empty value for WireGuard config key: {}", key.trim()));
        }

        match (section.as_str(), key_lc.as_str()) {
            ("[interface]", "privatekey") => has_private_key = true,
            ("[interface]", "address") => has_address = true,
            ("[interface]", "dns" | "mtu" | "listenport" | "fwmark" | "table") => {}
            ("[peer]", "publickey") => has_public_key = true,
            ("[peer]", "presharedkey" | "endpoint" | "allowedips" | "persistentkeepalive") => {}
            _ => {
                return Err(format!(
                    "Disallowed WireGuard config key '{}' in section '{}'",
                    key.trim(),
                    section
                ));
            }
        }
    }

    if !has_private_key || !has_address || !has_public_key {
        return Err(
            "WireGuard config must include PrivateKey, Address, and PublicKey".into(),
        );
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn stage_conf(conf: &Path, target: &Path) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    let body = std::fs::read_to_string(conf)
        .map_err(|e| format!("Could not read runtime config {}: {e}", conf.display()))?;
    validate_conf_text(&body)?;

    let parent = target.parent().unwrap_or_else(|| Path::new("/"));
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;

    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "scirocco.conf".into());
    let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{name}.tmp.{}.{seq}", std::process::id()));

    let write_res = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not stage the runtime config: {err}"));
    }
    if let Err(err) = std::fs::rename(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not replace {}: {err}", target.display()));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn install(tools: &Tools, conf: &Path) -> Result<(), String> {
    let wg_quick = tools
        .wg_quick
        .as_deref()
        .ok_or_else(|| "wg-quick was not found on PATH - install wireguard-tools.".to_string())?;

    let name = crate::config::TUNNEL_NAME;
    let target = Path::new("/etc/wireguard").join(format!("{name}.conf"));
    stage_conf(conf, &target)?;

    run(wg_quick, &["up", name])
        .map(|_| ())
        .map_err(|e| format!("Could not bring {name} up: {e}"))
}

#[cfg(windows)]
fn create_system_only_dir(dir: &Path) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{GetLastError, LocalFree, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;

    if let Some(parent) = dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    let mut size = 0u32;
    // Protected DACL: full access for SYSTEM and Builtin Administrators only.
    let sddl: Vec<u16> = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            &mut size,
        )
    };
    if converted == 0 {
        return Err("Could not build security descriptor for staged config directory".into());
    }

    let attrs = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let wide_dir: Vec<u16> = dir
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let ok = unsafe { CreateDirectoryW(wide_dir.as_ptr(), &attrs) };
    let err = unsafe { GetLastError() };
    unsafe {
        LocalFree(descriptor);
    }

    if ok == 0 && err != ERROR_ALREADY_EXISTS {
        return Err(format!(
            "Could not create staged config directory {} (Win32 error {err})",
            dir.display()
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn stage_conf_windows(conf: &Path, target: &Path) -> Result<(), String> {
    let body = std::fs::read_to_string(conf)
        .map_err(|e| format!("Could not read runtime config {}: {e}", conf.display()))?;
    validate_conf_text(&body)?;

    let parent = target
        .parent()
        .ok_or_else(|| "Staged config path has no parent directory".to_string())?;
    create_system_only_dir(parent)?;

    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("{}.conf", crate::config::TUNNEL_NAME));
    let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{name}.tmp.{}.{seq}", std::process::id()));

    if let Err(err) = std::fs::write(&tmp, body.as_bytes()) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not stage the runtime config: {err}"));
    }
    if let Err(err) = std::fs::rename(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not replace {}: {err}", target.display()));
    }
    Ok(())
}

#[cfg(windows)]
fn staged_conf_path_windows() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("Scirocco")
        .join("runtime")
        .join(format!("{}.conf", crate::config::TUNNEL_NAME))
}

#[cfg(windows)]
pub fn install(tools: &Tools, conf: &Path) -> Result<(), String> {
    let exe = tools.wireguard.as_deref().ok_or_else(|| {
        "wireguard.exe was not found in resources/ or Program Files\\WireGuard.".to_string()
    })?;

    if !conf.is_file() {
        return Err(format!("Runtime config missing at {}", conf.display()));
    }

    let staged = staged_conf_path_windows();
    stage_conf_windows(conf, &staged)?;

    run(exe, &["/installtunnelservice", &staged.display().to_string()])
        .map(|_| ())
        .map_err(|e| format!("Could not install the tunnel service: {e}"))
}

#[cfg(target_os = "linux")]
pub fn uninstall(tools: &Tools, name: &str) -> Result<(), String> {
    let wg_quick = tools
        .wg_quick
        .as_deref()
        .ok_or_else(|| "wg-quick was not found on PATH - install wireguard-tools.".to_string())?;
    run(wg_quick, &["down", name])
        .map(|_| ())
        .map_err(|e| format!("Could not bring {name} down: {e}"))
}

#[cfg(windows)]
pub fn uninstall(tools: &Tools, name: &str) -> Result<(), String> {
    let exe = tools.wireguard.as_deref().ok_or_else(|| {
        "wireguard.exe was not found in resources/ or Program Files\\WireGuard.".to_string()
    })?;
    run(exe, &["/uninstalltunnelservice", name])
        .map(|_| ())
        .map_err(|e| format!("Could not remove the tunnel service: {e}"))
}

fn missing_wg_error() -> String {
    if cfg!(windows) {
        "wg.exe was not found next to wireguard.exe or in Program Files.".to_string()
    } else {
        "wg was not found on PATH - install wireguard-tools.".to_string()
    }
}

pub fn set_endpoint(tools: &Tools, name: &str, pubkey: &str, endpoint: &str) -> Result<(), String> {
    let exe = tools.wg.as_deref().ok_or_else(missing_wg_error)?;

    if name.trim().is_empty() || pubkey.trim().is_empty() || endpoint.trim().is_empty() {
        return Err("set needs a tunnel name, a peer key and an endpoint".into());
    }

    run(
        exe,
        &["set", name.trim(), "peer", pubkey.trim(), "endpoint", endpoint.trim()],
    )
    .map(|_| ())
    .map_err(|e| format!("Could not move the tunnel endpoint: {e}"))
}

pub fn show(tools: &Tools, name: &str) -> Result<PeerStats, String> {
    let exe = tools.wg.as_deref().ok_or_else(missing_wg_error)?;
    let dump = run(exe, &["show", name, "dump"])?;
    Ok(parse_dump(&dump))
}

pub fn parse_dump(dump: &str) -> PeerStats {
    let mut stats = PeerStats::default();
    let mut latest_handshake = 0u64;

    for line in dump.lines().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 8 {
            continue;
        }
        let endpoint = {
            let raw = fields[2].trim();
            (!raw.is_empty() && raw != "(none)").then(|| raw.to_string())
        };
        let handshake = fields[4].parse::<u64>().unwrap_or(0);
        if handshake > latest_handshake {
            latest_handshake = handshake;
            stats.handshake_epoch = Some(handshake);
            if endpoint.is_some() {
                stats.endpoint = endpoint;
            }
        } else if stats.endpoint.is_none() && endpoint.is_some() {
            stats.endpoint = endpoint;
        }
        stats.rx_bytes += fields[5].parse::<u64>().unwrap_or(0);
        stats.tx_bytes += fields[6].parse::<u64>().unwrap_or(0);
    }

    stats
}

pub fn handshake_age(stats: &PeerStats) -> Option<u64> {
    let epoch = stats.handshake_epoch?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(now.saturating_sub(epoch))
}

#[cfg(windows)]
pub fn is_elevated() -> bool {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut size = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

#[cfg(unix)]
pub fn is_elevated() -> bool {
    extern "C" {
        fn geteuid() -> u32;
    }
    unsafe { geteuid() == 0 }
}

#[cfg(all(not(windows), not(unix)))]
pub fn is_elevated() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("scirocco-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resolves_the_first_root_that_holds_the_binary() {
        let base = TempDir::new("tools");
        let empty = base.0.join("empty");
        let staged = base.0.join("staged");
        std::fs::create_dir_all(&empty).expect("mkdir");
        std::fs::create_dir_all(staged.join("resources")).expect("mkdir");
        std::fs::write(staged.join("resources").join("wireguard.exe"), b"stub").expect("write");

        let roots = vec![empty.clone(), staged.join("resources")];
        let found = first_existing(&roots, "wireguard.exe").expect("found");
        assert_eq!(found, staged.join("resources").join("wireguard.exe"));
        assert!(first_existing(&roots, "wg.exe").is_none());

        #[cfg(windows)]
        {
            let tools = Tools::resolve(Some(&staged));
            assert_eq!(
                tools.wireguard.as_deref(),
                Some(staged.join("resources").join("wireguard.exe").as_path())
            );
        }
    }

    #[test]
    fn set_endpoint_refuses_without_wg() {
        let tools = Tools::default();
        let err = set_endpoint(&tools, "scirocco", "key", "1.2.3.4:1637").unwrap_err();
        assert!(err.contains("wg"), "{err}");
    }

    #[test]
    fn set_endpoint_needs_every_argument() {
        let tools = Tools {
            wg: Some(PathBuf::from("wg.exe")),
            ..Default::default()
        };
        assert!(set_endpoint(&tools, "", "key", "1.2.3.4:1637").is_err());
        assert!(set_endpoint(&tools, "scirocco", "  ", "1.2.3.4:1637").is_err());
        assert!(set_endpoint(&tools, "scirocco", "key", "").is_err());
    }

    #[test]
    fn parses_a_peer_dump_and_sums_traffic() {
        let dump = "priv\tpub\t51820\toff\n\
                    peerA\tpsk\t1.2.3.4:1637\t0.0.0.0/0\t1700000000\t1024\t2048\t25\n\
                    peerB\tpsk\t5.6.7.8:1637\t0.0.0.0/0\t1700000500\t512\t256\t25\n";
        let stats = parse_dump(dump);
        assert_eq!(stats.endpoint.as_deref(), Some("5.6.7.8:1637"));
        assert_eq!(stats.handshake_epoch, Some(1_700_000_500));
        assert_eq!(stats.rx_bytes, 1536);
        assert_eq!(stats.tx_bytes, 2304);
    }

    #[test]
    fn a_zero_handshake_reads_as_never() {
        let dump = "priv\tpub\t51820\toff\npeer\tpsk\t1.2.3.4:1637\t0.0.0.0/0\t0\t0\t0\t25\n";
        let stats = parse_dump(dump);
        assert_eq!(stats.endpoint.as_deref(), Some("1.2.3.4:1637"));
        assert_eq!(stats.handshake_epoch, None);
        assert_eq!(stats.rx_bytes, 0);
    }

    #[test]
    fn a_none_endpoint_parses_as_absent() {
        let dump = "priv\tpub\t51820\toff\npeer\tpsk\t(none)\t0.0.0.0/0\t0\t0\t0\t25\n";
        let stats = parse_dump(dump);
        assert_eq!(stats.endpoint, None);
        assert_eq!(stats.handshake_epoch, None);
    }

    #[test]
    fn a_dump_with_no_peers_is_empty() {
        let stats = parse_dump("priv\tpub\t51820\toff\n");
        assert_eq!(stats, PeerStats::default());
        assert_eq!(parse_dump(""), PeerStats::default());
    }

    #[test]
    fn handshake_age_is_none_without_a_handshake() {
        assert_eq!(handshake_age(&PeerStats::default()), None);
        let recent = PeerStats {
            handshake_epoch: Some(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_secs(),
            ),
            ..Default::default()
        };
        assert!(handshake_age(&recent).unwrap() < 5);
    }

    #[test]
    fn validate_conf_text_accepts_safe_conf_and_rejects_hooks() {
        let valid = "[Interface]\nAddress = 10.0.0.2/32\nPrivateKey = priv\nMTU = 1320\nDNS = 10.128.0.1\n\n[Peer]\nPublicKey = pub\nPresharedKey = psk\nEndpoint = 1.2.3.4:1637\nAllowedIPs = 0.0.0.0/0, ::/0\nPersistentKeepalive = 15\n";
        assert!(validate_conf_text(valid).is_ok());

        for bad_key in [
            "PostUp = cp /bin/sh /tmp/rootsh",
            "PreUp = id",
            "PostDown = rm -rf /",
            "PreDown = whoami",
            "SaveConfig = true",
            "UnknownKey = value",
        ] {
            let crafted = format!(
                "[Interface]\nAddress = 10.0.0.2/32\nPrivateKey = priv\n{bad_key}\n\n[Peer]\nPublicKey = pub\n"
            );
            assert!(validate_conf_text(&crafted).is_err(), "should reject {bad_key}");
        }

        let missing_peer = "[Interface]\nAddress = 10.0.0.2/32\nPrivateKey = priv\n";
        assert!(validate_conf_text(missing_peer).is_err());

        let bad_section = "[Interface]\nAddress = 10.0.0.2/32\nPrivateKey = priv\n\n[Evil]\nFoo = bar\n";
        assert!(validate_conf_text(bad_section).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stages_the_conf_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let temp = TempDir::new("stage-conf");
        let source = temp.0.join("source.conf");
        let target = temp.0.join("etc").join("wireguard").join("scirocco.conf");
        let body = "[Interface]\nAddress = 10.0.0.2/32\nPrivateKey = secret\n\n[Peer]\nPublicKey = pub\n";
        std::fs::write(&source, body).expect("write source");
        std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o644))
            .expect("loosen source");

        stage_conf(&source, &target).expect("stage");
        let mode = std::fs::metadata(&target)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(std::fs::read_to_string(&target).expect("read"), body);
    }
}
