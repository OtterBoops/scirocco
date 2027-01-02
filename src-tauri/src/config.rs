use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::model::{Preset, Target, WgProfile};

pub const APP_IDENTIFIER: &str = "space.ottr.scirocco";
pub const TUNNEL_NAME: &str = "scirocco";
pub const ALLOWED_WG_PORTS: [u16; 3] = [1637, 51820, 47107];
pub const DEFAULT_WG_PORT: u16 = 1637;
pub const LAN_BYPASS_CIDRS: [&str; 5] = [
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
    "fe80::/10",
];
pub const MTU_MIN: u32 = 1280;
pub const MTU_MAX: u32 = 9000;
const DEFAULT_TEMPLATE_FILE: &str = "AirVPN_All-servers_UDP-1637-Entry3.conf";

static SETTINGS_LOCK: Mutex<()> = Mutex::new(());
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn default_wg_port() -> u16 {
    DEFAULT_WG_PORT
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Persisted {
    #[serde(default)]
    pub template_path: Option<String>,
    #[serde(default)]
    pub presets: Option<Vec<Preset>>,
    #[serde(default)]
    pub zoom: Option<f64>,
    #[serde(default)]
    pub profile: Option<WgProfile>,
    #[serde(default)]
    pub last_target: Option<Target>,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default)]
    pub auto_connect: bool,
    #[serde(default = "default_wg_port")]
    pub wg_port: u16,
    #[serde(default = "default_true")]
    pub auto_failover: bool,
    #[serde(default)]
    pub kill_switch: bool,
    #[serde(default)]
    pub allow_lan: bool,
    #[serde(default = "default_true")]
    pub notify_on_failover: bool,
    #[serde(default)]
    pub excluded_cidrs: Vec<String>,
    #[serde(default)]
    pub dns_override: Option<String>,
    #[serde(default)]
    pub mtu_override: Option<u32>,
}

impl Default for Persisted {
    fn default() -> Self {
        Self {
            template_path: None,
            presets: None,
            zoom: None,
            profile: None,
            last_target: None,
            start_minimized: false,
            auto_connect: false,
            wg_port: DEFAULT_WG_PORT,
            auto_failover: true,
            kill_switch: false,
            allow_lan: false,
            notify_on_failover: true,
            excluded_cidrs: Vec::new(),
            dns_override: None,
            mtu_override: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoutingConfig {
    pub allow_lan: bool,
    pub excluded_cidrs: Vec<String>,
    pub dns_override: Option<String>,
    pub mtu_override: Option<u32>,
}

pub const ZOOM_MIN: f64 = 0.85;
pub const ZOOM_MAX: f64 = 1.25;
pub const ZOOM_DEFAULT: f64 = 1.0;

pub fn clamp_zoom(factor: f64) -> f64 {
    if factor.is_nan() {
        return ZOOM_DEFAULT;
    }
    let clamped = factor.clamp(ZOOM_MIN, ZOOM_MAX);
    (clamped * 100.0).round() / 100.0
}

pub fn last_target(app: &AppHandle) -> Option<Target> {
    load(app).last_target
}

pub fn save_last_target(app: &AppHandle, target: Option<Target>) -> Result<(), String> {
    update_settings(app, |current| {
        current.last_target = target;
    })
}

pub fn start_minimized(app: &AppHandle) -> bool {
    load(app).start_minimized
}

pub fn auto_connect(app: &AppHandle) -> bool {
    load(app).auto_connect
}

pub fn save_launch_prefs(
    app: &AppHandle,
    start_minimized: bool,
    auto_connect: bool,
) -> Result<(), String> {
    update_settings(app, |current| {
        current.start_minimized = start_minimized;
        current.auto_connect = auto_connect;
    })
}

pub fn normalize_wg_port(port: u16) -> u16 {
    if ALLOWED_WG_PORTS.contains(&port) {
        port
    } else {
        DEFAULT_WG_PORT
    }
}

pub fn wg_port(app: &AppHandle) -> u16 {
    normalize_wg_port(load(app).wg_port)
}

pub fn save_wg_port(app: &AppHandle, port: u16) -> Result<u16, String> {
    if !ALLOWED_WG_PORTS.contains(&port) {
        return Err(format!("Unsupported WireGuard port: {port}"));
    }
    update_settings(app, |current| {
        current.wg_port = port;
    })?;
    Ok(port)
}

pub fn auto_failover(app: &AppHandle) -> bool {
    load(app).auto_failover
}

pub fn save_auto_failover(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    update_settings(app, |current| {
        current.auto_failover = enabled;
    })?;
    Ok(enabled)
}

pub fn kill_switch(app: &AppHandle) -> bool {
    load(app).kill_switch
}

pub fn save_kill_switch(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    update_settings(app, |current| {
        current.kill_switch = enabled;
    })?;
    Ok(enabled)
}

pub fn allow_lan(app: &AppHandle) -> bool {
    load(app).allow_lan
}

pub fn save_allow_lan(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    update_settings(app, |current| {
        current.allow_lan = enabled;
    })?;
    Ok(enabled)
}

pub fn notify_on_failover(app: &AppHandle) -> bool {
    load(app).notify_on_failover
}

pub fn save_notify_on_failover(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    update_settings(app, |current| {
        current.notify_on_failover = enabled;
    })?;
    Ok(enabled)
}

pub fn routing_config(app: &AppHandle) -> RoutingConfig {
    let persisted = load(app);
    RoutingConfig {
        allow_lan: persisted.allow_lan,
        excluded_cidrs: persisted.excluded_cidrs,
        dns_override: persisted.dns_override,
        mtu_override: persisted.mtu_override,
    }
}

pub fn routing_config_default() -> RoutingConfig {
    let persisted = load_default();
    RoutingConfig {
        allow_lan: persisted.allow_lan,
        excluded_cidrs: persisted.excluded_cidrs,
        dns_override: persisted.dns_override,
        mtu_override: persisted.mtu_override,
    }
}

pub fn save_routing_config(
    app: &AppHandle,
    routing: RoutingConfig,
) -> Result<RoutingConfig, String> {
    let sanitized = sanitize_routing(routing)?;
    update_settings(app, |current| {
        current.allow_lan = sanitized.allow_lan;
        current.excluded_cidrs = sanitized.excluded_cidrs.clone();
        current.dns_override = sanitized.dns_override.clone();
        current.mtu_override = sanitized.mtu_override;
    })?;
    Ok(sanitized)
}

pub fn zoom(app: &AppHandle) -> f64 {
    clamp_zoom(load(app).zoom.unwrap_or(ZOOM_DEFAULT))
}

pub fn save_zoom(app: &AppHandle, factor: f64) -> Result<f64, String> {
    let value = clamp_zoom(factor);
    update_settings(app, |current| {
        current.zoom = Some(value);
    })?;
    Ok(value)
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

pub fn default_template() -> PathBuf {
    home().join("Downloads").join(DEFAULT_TEMPLATE_FILE)
}

#[cfg(windows)]
pub fn app_config_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|base| PathBuf::from(base).join(APP_IDENTIFIER))
        .unwrap_or_else(|| home().join(".scirocco"))
}

#[cfg(target_os = "macos")]
pub fn app_config_dir() -> PathBuf {
    let base = home();
    if base.as_os_str().is_empty() {
        return PathBuf::from(".scirocco");
    }
    base.join("Library")
        .join("Application Support")
        .join(APP_IDENTIFIER)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn app_config_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        let path = PathBuf::from(xdg);
        if path.is_absolute() {
            return path.join(APP_IDENTIFIER);
        }
    }
    let base = home();
    if base.as_os_str().is_empty() {
        return PathBuf::from(".scirocco");
    }
    base.join(".config").join(APP_IDENTIFIER)
}

#[cfg(all(not(windows), not(unix)))]
pub fn app_config_dir() -> PathBuf {
    home().join(".scirocco")
}

#[cfg(windows)]
pub fn app_local_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|base| PathBuf::from(base).join(APP_IDENTIFIER))
        .unwrap_or_else(|| home().join(".scirocco"))
}

#[cfg(target_os = "macos")]
pub fn app_local_data_dir() -> PathBuf {
    app_config_dir()
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn app_local_data_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        let path = PathBuf::from(xdg);
        if path.is_absolute() {
            return path.join(APP_IDENTIFIER);
        }
    }
    let base = home();
    if base.as_os_str().is_empty() {
        return PathBuf::from(".scirocco");
    }
    base.join(".local").join("share").join(APP_IDENTIFIER)
}

#[cfg(all(not(windows), not(unix)))]
pub fn app_local_data_dir() -> PathBuf {
    home().join(".scirocco")
}

pub fn default_settings_file() -> PathBuf {
    app_config_dir().join("settings.json")
}

pub fn default_runtime_conf_path() -> PathBuf {
    app_local_data_dir()
        .join("runtime")
        .join(format!("{TUNNEL_NAME}.conf"))
}

pub fn settings_file(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| app_config_dir())
        .join("settings.json")
}

pub fn load(app: &AppHandle) -> Persisted {
    load_from(&settings_file(app))
}

pub fn load_default() -> Persisted {
    load_from(&default_settings_file())
}

pub fn presets_default() -> Vec<Preset> {
    load_default().presets.unwrap_or_else(crate::model::presets)
}

pub fn wg_port_default() -> u16 {
    normalize_wg_port(load_default().wg_port)
}

pub fn last_target_default() -> Option<Target> {
    load_default().last_target
}

pub fn save_last_target_default(target: Option<Target>) -> Result<(), String> {
    update_settings_at(&default_settings_file(), |current| {
        current.last_target = target;
    })
}

fn load_from(path: &Path) -> Persisted {
    let _guard = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_from_unlocked(path)
}

fn load_from_unlocked(path: &Path) -> Persisted {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Persisted::default(),
        Err(err) => {
            eprintln!(
                "settings at {} could not be read ({err}); leaving file in place",
                path.display()
            );
            return Persisted::default();
        }
    };
    match serde_json::from_str::<Persisted>(&raw) {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!(
                "settings at {} could not be parsed ({err}); preserving the file",
                path.display()
            );
            preserve_corrupt(path);
            Persisted::default()
        }
    }
}

fn try_load_from_unlocked(path: &Path) -> Result<Persisted, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Persisted::default()),
        Err(err) => {
            return Err(format!(
                "Refusing to overwrite unreadable settings at {}: {err}",
                path.display()
            ));
        }
    };
    serde_json::from_str::<Persisted>(&raw).map_err(|err| {
        format!(
            "Refusing to overwrite corrupt settings at {}: {err}",
            path.display()
        )
    })
}

fn corrupt_backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings.json".into());
    let first = path.with_file_name(format!("{name}.corrupt-backup"));
    if !first.exists() {
        return first;
    }
    for suffix in 1u32.. {
        let candidate = path.with_file_name(format!("{name}.corrupt-backup.{suffix}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

fn preserve_corrupt(path: &Path) {
    if !path.is_file() {
        return;
    }
    let backup = corrupt_backup_path(path);
    if let Err(err) = std::fs::rename(path, &backup) {
        eprintln!(
            "could not back up {} to {}: {err}",
            path.display(),
            backup.display()
        );
    }
}

fn existing_settings_are_valid(path: &Path) -> bool {
    match std::fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<Persisted>(&raw).is_ok(),
        Err(err) => err.kind() == std::io::ErrorKind::NotFound,
    }
}

fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings.json".into());
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!("{name}.tmp.{}.{seq}", std::process::id()))
}

#[cfg(unix)]
fn write_private(path: &Path, body: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(body.as_bytes())?;
    file.sync_all()?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn write_private(path: &Path, body: &str) -> std::io::Result<()> {
    std::fs::write(path, body)
}

pub fn save(app: &AppHandle, value: &Persisted) -> Result<(), String> {
    save_to(&settings_file(app), value)
}

fn save_to(path: &Path, value: &Persisted) -> Result<(), String> {
    let _guard = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    save_to_unlocked(path, value)
}

fn update_settings(app: &AppHandle, f: impl FnOnce(&mut Persisted)) -> Result<(), String> {
    update_settings_at(&settings_file(app), f)
}

fn update_settings_at(path: &Path, f: impl FnOnce(&mut Persisted)) -> Result<(), String> {
    let _guard = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut current = try_load_from_unlocked(path)?;
    f(&mut current);
    save_to_unlocked(path, &current)
}

fn save_to_unlocked(path: &Path, value: &Persisted) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create config dir: {e}"))?;
    }
    if !existing_settings_are_valid(path) {
        return Err(format!(
            "Refusing to overwrite unreadable settings at {}",
            path.display()
        ));
    }
    let body = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = temp_path(path);
    if let Err(err) = write_private(&tmp, &body) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not write settings: {err}"));
    }
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not replace settings: {err}"));
    }
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        if let Ok(dir) = std::fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

pub fn presets(app: &AppHandle) -> Vec<Preset> {
    load(app).presets.unwrap_or_else(crate::model::presets)
}

pub fn save_presets(app: &AppHandle, presets: Vec<Preset>) -> Result<(), String> {
    update_settings(app, |current| {
        current.presets = Some(presets);
    })
}

pub fn sanitize_presets(presets: Vec<Preset>) -> Result<Vec<Preset>, String> {
    let mut out: Vec<Preset> = Vec::with_capacity(presets.len());

    for preset in presets {
        let endpoint = validate_endpoint(&preset.endpoint)?;
        let label = preset.label.trim().to_string();
        if label.is_empty() {
            return Err("A pinned location needs a label".into());
        }
        if out
            .iter()
            .any(|pin: &Preset| pin.endpoint.eq_ignore_ascii_case(&endpoint))
        {
            continue;
        }
        let id = match preset.id.trim() {
            "" => endpoint.clone(),
            other => other.to_string(),
        };
        out.push(Preset {
            id,
            label,
            region: preset.region.trim().to_string(),
            endpoint,
        });
    }

    Ok(out)
}

pub fn profile(app: &AppHandle) -> Option<WgProfile> {
    profile_from(&settings_file(app))
}

pub fn profile_default() -> Option<WgProfile> {
    profile_from(&default_settings_file())
}

pub fn profile_from(path: &Path) -> Option<WgProfile> {
    let _guard = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut stored = load_from_unlocked(path);
    if let Some(profile) = stored.profile {
        return Some(profile);
    }

    let migrated = migrate_from_template(&stored)?;
    stored.profile = Some(migrated.clone());
    let _ = save_to_unlocked(path, &stored);
    Some(migrated)
}

fn migrate_from_template(stored: &Persisted) -> Option<WgProfile> {
    let path = stored
        .template_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| {
            let fallback = default_template();
            fallback.is_file().then_some(fallback)
        })?;

    let text = std::fs::read_to_string(path).ok()?;
    parse_conf(&text).ok()
}

fn check_no_control_chars(label: &str, value: &str) -> Result<(), String> {
    if value.chars().any(char::is_control) {
        return Err(format!("{label} contains invalid control characters"));
    }
    Ok(())
}

pub fn validate_profile(profile: &WgProfile) -> Result<(), String> {
    check_no_control_chars("PrivateKey", &profile.private_key)?;
    check_no_control_chars("Address", &profile.address)?;
    if let Some(psk) = profile.preshared_key.as_deref() {
        check_no_control_chars("PresharedKey", psk)?;
    }
    if let Some(pubkey) = profile.public_key.as_deref() {
        check_no_control_chars("PublicKey", pubkey)?;
    }
    if let Some(dns) = profile.dns.as_deref() {
        check_no_control_chars("DNS", dns)?;
    }
    Ok(())
}

pub fn save_profile(app: &AppHandle, profile: WgProfile) -> Result<(), String> {
    validate_profile(&profile)?;
    update_settings(app, |current| {
        current.profile = Some(profile);
    })
}

pub fn runtime_conf_path(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| app_local_data_dir())
        .join("runtime");
    dir.join(format!("{TUNNEL_NAME}.conf"))
}

fn field<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    value
        .split_once('=')
        .filter(|(key, _)| key.trim().eq_ignore_ascii_case(name))
        .map(|(_, rest)| rest.trim())
        .filter(|rest| !rest.is_empty())
}

pub fn parse_conf(text: &str) -> Result<WgProfile, String> {
    let mut section = String::new();
    let mut private_key = None;
    let mut address = None;
    let mut dns = None;
    let mut mtu = None;
    let mut public_key = None;
    let mut preshared_key = None;
    let mut keepalive = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_ascii_lowercase();
            continue;
        }

        match section.as_str() {
            "[interface]" => {
                if let Some(value) = field(trimmed, "privatekey") {
                    private_key = Some(value.to_string());
                }
                if let Some(value) = field(trimmed, "address") {
                    address = Some(value.to_string());
                }
                if let Some(value) = field(trimmed, "dns") {
                    dns = Some(value.to_string());
                }
                if let Some(value) = field(trimmed, "mtu") {
                    mtu = value.parse::<u32>().ok();
                }
            }
            "[peer]" => {
                if let Some(value) = field(trimmed, "publickey") {
                    public_key = Some(value.to_string());
                }
                if let Some(value) = field(trimmed, "presharedkey") {
                    preshared_key = Some(value.to_string());
                }
                if let Some(value) = field(trimmed, "persistentkeepalive") {
                    keepalive = value.parse::<u32>().ok();
                }
            }
            _ => {}
        }
    }

    let private_key = private_key.ok_or("That config has no PrivateKey under [Interface]")?;
    let address = address.ok_or("That config has no Address under [Interface]")?;
    if !address.contains('/') {
        return Err("The address must include a prefix length, e.g. 10.0.0.2/32".into());
    }

    let profile = WgProfile {
        private_key,
        preshared_key,
        address,
        public_key,
        dns,
        mtu,
        keepalive,
    };
    validate_profile(&profile)?;
    Ok(profile)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cidr {
    V4(u32, u8),
    V6(u128, u8),
}

impl fmt::Display for Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::V4(net, prefix) => write!(f, "{}/{prefix}", Ipv4Addr::from(net)),
            Self::V6(net, prefix) => write!(f, "{}/{prefix}", Ipv6Addr::from(net)),
        }
    }
}

fn mask_v4(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else {
        !0u32 << (32 - prefix)
    }
}

fn mask_v6(prefix: u8) -> u128 {
    if prefix == 0 {
        0
    } else {
        !0u128 << (128 - prefix)
    }
}

fn parse_cidr(raw: &str) -> Result<Cidr, String> {
    let trimmed = raw.trim();
    let (ip_str, prefix_str) = trimmed
        .split_once('/')
        .ok_or_else(|| format!("Invalid CIDR (missing prefix length): {trimmed}"))?;
    let addr: IpAddr = ip_str
        .trim()
        .parse()
        .map_err(|_| format!("Invalid IP address in CIDR: {trimmed}"))?;
    let prefix: u8 = prefix_str
        .trim()
        .parse()
        .map_err(|_| format!("Invalid prefix length in CIDR: {trimmed}"))?;

    match addr {
        IpAddr::V4(v4) => {
            if prefix > 32 {
                return Err(format!("IPv4 prefix length must be 0..=32: {trimmed}"));
            }
            Ok(Cidr::V4(u32::from(v4) & mask_v4(prefix), prefix))
        }
        IpAddr::V6(v6) => {
            if prefix > 128 {
                return Err(format!("IPv6 prefix length must be 0..=128: {trimmed}"));
            }
            Ok(Cidr::V6(u128::from(v6) & mask_v6(prefix), prefix))
        }
    }
}

fn subtract_v4(block: (u32, u8), exclude: (u32, u8)) -> Vec<(u32, u8)> {
    let (a_net, a_prefix) = block;
    let (b_net, b_prefix) = exclude;
    let common = mask_v4(a_prefix.min(b_prefix));
    if (a_net & common) != (b_net & common) {
        return vec![block];
    }
    if b_prefix <= a_prefix {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(usize::from(b_prefix - a_prefix));
    let mut cur_net = a_net;
    let mut cur_prefix = a_prefix;
    while cur_prefix < b_prefix {
        let next_prefix = cur_prefix + 1;
        let bit = 1u32 << (32 - next_prefix);
        if (b_net & bit) == 0 {
            out.push((cur_net | bit, next_prefix));
        } else {
            out.push((cur_net, next_prefix));
            cur_net |= bit;
        }
        cur_prefix = next_prefix;
    }
    out
}

fn subtract_v6(block: (u128, u8), exclude: (u128, u8)) -> Vec<(u128, u8)> {
    let (a_net, a_prefix) = block;
    let (b_net, b_prefix) = exclude;
    let common = mask_v6(a_prefix.min(b_prefix));
    if (a_net & common) != (b_net & common) {
        return vec![block];
    }
    if b_prefix <= a_prefix {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(usize::from(b_prefix - a_prefix));
    let mut cur_net = a_net;
    let mut cur_prefix = a_prefix;
    while cur_prefix < b_prefix {
        let next_prefix = cur_prefix + 1;
        let bit = 1u128 << (128 - next_prefix);
        if (b_net & bit) == 0 {
            out.push((cur_net | bit, next_prefix));
        } else {
            out.push((cur_net, next_prefix));
            cur_net |= bit;
        }
        cur_prefix = next_prefix;
    }
    out
}

fn subtract_all_v4(excludes: &[(u32, u8)]) -> Vec<(u32, u8)> {
    let mut blocks = vec![(0u32, 0u8)];
    for &ex in excludes {
        let mut next = Vec::with_capacity(blocks.len());
        for block in blocks {
            next.extend(subtract_v4(block, ex));
        }
        blocks = next;
        if blocks.is_empty() {
            break;
        }
    }
    blocks.sort_unstable();
    blocks
}

fn subtract_all_v6(excludes: &[(u128, u8)]) -> Vec<(u128, u8)> {
    let mut blocks = vec![(0u128, 0u8)];
    for &ex in excludes {
        let mut next = Vec::with_capacity(blocks.len());
        for block in blocks {
            next.extend(subtract_v6(block, ex));
        }
        blocks = next;
        if blocks.is_empty() {
            break;
        }
    }
    blocks.sort_unstable();
    blocks
}

pub fn compute_allowed_ips(allow_lan: bool, excluded_cidrs: &[String]) -> Result<String, String> {
    let mut v4_excludes = Vec::new();
    let mut v6_excludes = Vec::new();

    let mut push_cidr = |raw: &str| -> Result<(), String> {
        match parse_cidr(raw)? {
            Cidr::V4(net, prefix) => v4_excludes.push((net, prefix)),
            Cidr::V6(net, prefix) => v6_excludes.push((net, prefix)),
        }
        Ok(())
    };

    if allow_lan {
        for cidr in LAN_BYPASS_CIDRS {
            push_cidr(cidr)?;
        }
    }

    for raw in excluded_cidrs {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            push_cidr(trimmed)?;
        }
    }

    if v4_excludes.is_empty() && v6_excludes.is_empty() {
        return Ok(crate::model::AIRVPN_ALLOWED_IPS.to_string());
    }

    let mut parts = Vec::new();
    for (net, prefix) in subtract_all_v4(&v4_excludes) {
        parts.push(Cidr::V4(net, prefix).to_string());
    }
    for (net, prefix) in subtract_all_v6(&v6_excludes) {
        parts.push(Cidr::V6(net, prefix).to_string());
    }

    if parts.is_empty() {
        return Err("Excluded CIDRs cannot block all traffic".into());
    }

    Ok(parts.join(", "))
}

fn sanitize_dns_override(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    check_no_control_chars("DNS", trimmed)?;
    let mut servers = Vec::new();
    for part in trimmed.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        let ip: IpAddr = token
            .parse()
            .map_err(|_| format!("Invalid DNS server address: {token}"))?;
        servers.push(ip.to_string());
    }
    if servers.is_empty() {
        return Ok(None);
    }
    Ok(Some(servers.join(", ")))
}

fn validate_mtu_override(mtu: Option<u32>) -> Result<Option<u32>, String> {
    if let Some(value) = mtu {
        if !(MTU_MIN..=MTU_MAX).contains(&value) {
            return Err(format!("MTU must be between {MTU_MIN} and {MTU_MAX}"));
        }
    }
    Ok(mtu)
}

pub fn sanitize_routing(routing: RoutingConfig) -> Result<RoutingConfig, String> {
    let mut excluded_cidrs = Vec::with_capacity(routing.excluded_cidrs.len());
    for raw in routing.excluded_cidrs {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        check_no_control_chars("Excluded CIDR", trimmed)?;
        let normalized = parse_cidr(trimmed)?.to_string();
        if !excluded_cidrs.contains(&normalized) {
            excluded_cidrs.push(normalized);
        }
    }
    let dns_override = sanitize_dns_override(routing.dns_override)?;
    let mtu_override = validate_mtu_override(routing.mtu_override)?;
    let _ = compute_allowed_ips(routing.allow_lan, &excluded_cidrs)?;
    Ok(RoutingConfig {
        allow_lan: routing.allow_lan,
        excluded_cidrs,
        dns_override,
        mtu_override,
    })
}

pub fn render_conf(
    profile: &WgProfile,
    endpoint: &str,
    routing: &RoutingConfig,
) -> Result<String, String> {
    validate_profile(profile)?;
    let routing = sanitize_routing(routing.clone())?;
    let endpoint = validate_endpoint(endpoint)?;
    let allowed_ips = compute_allowed_ips(routing.allow_lan, &routing.excluded_cidrs)?;

    let public_key = profile
        .public_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .unwrap_or(crate::model::AIRVPN_PUBLIC_KEY);
    let dns = routing
        .dns_override
        .as_deref()
        .or_else(|| {
            profile
                .dns
                .as_deref()
                .map(str::trim)
                .filter(|dns| !dns.is_empty())
        })
        .unwrap_or(crate::model::AIRVPN_DNS);
    let mtu = routing
        .mtu_override
        .or(profile.mtu)
        .unwrap_or(crate::model::AIRVPN_MTU);
    let keepalive = profile.keepalive.unwrap_or(crate::model::AIRVPN_KEEPALIVE);

    let mut out = String::new();
    out.push_str("[Interface]\n");
    out.push_str(&format!("Address = {}\n", profile.address));
    out.push_str(&format!("PrivateKey = {}\n", profile.private_key));
    out.push_str(&format!("MTU = {mtu}\n"));
    out.push_str(&format!("DNS = {dns}\n"));
    out.push_str("\n[Peer]\n");
    out.push_str(&format!("PublicKey = {public_key}\n"));
    if let Some(preshared) = profile
        .preshared_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        out.push_str(&format!("PresharedKey = {preshared}\n"));
    }
    out.push_str(&format!("Endpoint = {endpoint}\n"));
    out.push_str(&format!("AllowedIPs = {allowed_ips}\n"));
    out.push_str(&format!("PersistentKeepalive = {keepalive}\n"));
    Ok(out)
}

pub fn fingerprint(profile: &WgProfile, routing: &RoutingConfig) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };

    mix(profile.private_key.as_bytes());
    mix(profile.address.as_bytes());
    mix(profile.preshared_key.as_deref().unwrap_or("").as_bytes());
    mix(profile.public_key.as_deref().unwrap_or("").as_bytes());
    mix(profile.dns.as_deref().unwrap_or("").as_bytes());
    mix(&profile.mtu.unwrap_or(0).to_le_bytes());
    mix(&profile.keepalive.unwrap_or(0).to_le_bytes());
    mix(&[u8::from(routing.allow_lan)]);
    mix(&(routing.excluded_cidrs.len() as u64).to_le_bytes());
    for cidr in &routing.excluded_cidrs {
        mix(cidr.as_bytes());
    }
    mix(routing.dns_override.as_deref().unwrap_or("").as_bytes());
    mix(&routing.mtu_override.unwrap_or(0).to_le_bytes());
    format!("{hash:016x}")
}

pub fn write_runtime(
    app: &AppHandle,
    profile: &WgProfile,
    endpoint: &str,
    routing: &RoutingConfig,
) -> Result<PathBuf, String> {
    write_runtime_to(&runtime_conf_path(app), profile, endpoint, routing)
}

pub fn write_runtime_default(profile: &WgProfile, endpoint: &str) -> Result<PathBuf, String> {
    let routing = routing_config_default();
    write_runtime_to(&default_runtime_conf_path(), profile, endpoint, &routing)
}

pub fn runtime_fingerprint_path(conf_path: &Path) -> PathBuf {
    conf_path.with_extension("fingerprint")
}

pub fn read_runtime_fingerprint(conf_path: &Path) -> Option<String> {
    let value = std::fs::read_to_string(runtime_fingerprint_path(conf_path)).ok()?;
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn write_runtime_fingerprint(conf_path: &Path, fingerprint: &str) -> Result<(), String> {
    let path = runtime_fingerprint_path(conf_path);
    write_private(&path, fingerprint)
        .map_err(|e| format!("Could not write runtime fingerprint: {e}"))
}

pub fn write_runtime_to(
    path: &Path,
    profile: &WgProfile,
    endpoint: &str,
    routing: &RoutingConfig,
) -> Result<PathBuf, String> {
    let body = render_conf(profile, endpoint, routing)?;
    write_runtime_conf(path, &body)?;
    Ok(path.to_path_buf())
}

fn write_runtime_conf(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create runtime directory: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("Could not restrict runtime directory: {e}"))?;
        }
    }
    write_private(path, body).map_err(|e| format!("Could not write the runtime config: {e}"))
}

pub fn validate_endpoint(endpoint: &str) -> Result<String, String> {
    let value = endpoint.trim();
    check_no_control_chars("Endpoint", value)?;
    let (host, port) = value
        .rsplit_once(':')
        .ok_or_else(|| "Endpoint must look like host:port".to_string())?;
    if host.is_empty() || host.contains(char::is_whitespace) {
        return Err("Endpoint host is empty".into());
    }
    let port_num = port
        .parse::<u16>()
        .map_err(|_| "Endpoint port is not a number".to_string())?;
    if port_num == 0 {
        return Err("Endpoint port must be between 1 and 65535".into());
    }
    Ok(value.to_string())
}

pub fn with_port(endpoint: &str, port: u16) -> Result<String, String> {
    let valid = validate_endpoint(endpoint)?;
    let (host, _) = valid
        .rsplit_once(':')
        .ok_or_else(|| "Endpoint must look like host:port".to_string())?;
    Ok(format!("{host}:{port}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = "[Interface]\nAddress = 10.0.0.2/32\nPrivateKey = test-private\nMTU = 1320\nDNS = 10.128.0.1\n\n[Peer]\nPublicKey = test-public\nPresharedKey = test-shared\nEndpoint = earth3.vpn.airdns.org:1637\nAllowedIPs = 0.0.0.0/0,::/0\n";

    #[test]
    fn parses_a_conf_into_a_profile() {
        let profile = parse_conf(TEMPLATE).expect("parse");
        assert_eq!(profile.private_key, "test-private");
        assert_eq!(profile.address, "10.0.0.2/32");
        assert_eq!(profile.preshared_key.as_deref(), Some("test-shared"));
        assert_eq!(profile.public_key.as_deref(), Some("test-public"));
        assert_eq!(profile.mtu, Some(1320));
        assert!(profile.ready());
    }

    #[test]
    fn refuses_a_conf_without_credentials() {
        assert!(parse_conf("[Interface]\nAddress = 10.0.0.2/32\n").is_err());
        assert!(parse_conf("[Interface]\nPrivateKey = key\n").is_err());
        assert!(parse_conf("[Interface]\nPrivateKey = key\nAddress = 10.0.0.2\n").is_err());
    }

    #[test]
    fn renders_the_airvpn_defaults_when_unspecified() {
        let profile = WgProfile {
            private_key: "private".into(),
            address: "10.0.0.2/32".into(),
            ..Default::default()
        };
        let conf = render_conf(&profile, "1.2.3.4:1637", &RoutingConfig::default()).expect("render");

        assert!(conf.contains("Endpoint = 1.2.3.4:1637"));
        assert!(conf.contains(crate::model::AIRVPN_PUBLIC_KEY));
        assert!(conf.contains("MTU = 1320"));
        assert!(conf.contains("DNS = 10.128.0.1, fd7d:76ee:e68f:a993::1"));
        assert!(conf.contains("AllowedIPs = 0.0.0.0/0, ::/0"));
        assert!(conf.contains("PersistentKeepalive = 15"));
        assert!(!conf.contains("PresharedKey"));
    }

    #[test]
    fn falls_back_to_airvpn_defaults_for_blank_public_key_and_dns() {
        for blank in ["", "   \t  "] {
            let profile = WgProfile {
                private_key: "private".into(),
                address: "10.0.0.2/32".into(),
                public_key: Some(blank.into()),
                dns: Some(blank.into()),
                ..Default::default()
            };
            let conf =
                render_conf(&profile, "1.2.3.4:1637", &RoutingConfig::default()).expect("render");

            assert!(conf.contains(&format!("PublicKey = {}", crate::model::AIRVPN_PUBLIC_KEY)));
            assert!(conf.contains(&format!("DNS = {}", crate::model::AIRVPN_DNS)));
            crate::wireguard::validate_conf_text(&conf).expect("valid conf");
        }

        let padded = WgProfile {
            private_key: "private".into(),
            address: "10.0.0.2/32".into(),
            public_key: Some("  custom-key  ".into()),
            dns: Some("  1.1.1.1  ".into()),
            ..Default::default()
        };
        let conf =
            render_conf(&padded, "1.2.3.4:1637", &RoutingConfig::default()).expect("render");
        assert!(conf.contains("PublicKey = custom-key"));
        assert!(conf.contains("DNS = 1.1.1.1"));
        crate::wireguard::validate_conf_text(&conf).expect("valid conf");
    }

    #[test]
    fn renders_a_parsed_conf_with_its_own_peer_key() {
        let profile = parse_conf(TEMPLATE).expect("parse");
        let conf = render_conf(&profile, "198.54.129.54:1637", &RoutingConfig::default())
            .expect("render");
        assert!(conf.contains("PublicKey = test-public"));
        assert!(conf.contains("PresharedKey = test-shared"));
        assert!(conf.contains("Endpoint = 198.54.129.54:1637"));
    }

    #[test]
    fn render_conf_trims_and_omits_whitespace_only_preshared_key() {
        let blank = WgProfile {
            private_key: "private".into(),
            address: "10.0.0.2/32".into(),
            preshared_key: Some("   ".into()),
            ..Default::default()
        };
        let conf =
            render_conf(&blank, "1.2.3.4:1637", &RoutingConfig::default()).expect("render blank");
        assert!(!conf.contains("PresharedKey"));

        let padded = WgProfile {
            preshared_key: Some("  test-shared  ".into()),
            ..blank
        };
        let conf =
            render_conf(&padded, "1.2.3.4:1637", &RoutingConfig::default()).expect("render padded");
        assert!(conf.contains("PresharedKey = test-shared\n"));
    }

    #[test]
    fn endpoint_validation() {
        assert!(validate_endpoint("ch3.vpn.airdns.org:1637").is_ok());
        assert!(validate_endpoint("198.44.159.133:1637").is_ok());
        assert!(validate_endpoint("no-port").is_err());
        assert!(validate_endpoint(":1637").is_err());
        assert!(validate_endpoint("host:notaport").is_err());
        assert!(validate_endpoint("1.2.3.4:0").is_err());
        assert!(validate_endpoint("1.2.3.4\x07:1637").is_err());
        assert!(validate_endpoint("1.2.3.4\n:1637").is_err());
    }

    #[test]
    fn with_port_replaces_trailing_port() {
        assert_eq!(
            with_port("ch3.vpn.airdns.org:1637", 47107).expect("rewrite"),
            "ch3.vpn.airdns.org:47107"
        );
        assert_eq!(
            with_port(" 198.44.159.133:1637 ", 51820).expect("rewrite"),
            "198.44.159.133:51820"
        );
        assert!(with_port("no-port", 47107).is_err());
        assert!(with_port(":1637", 47107).is_err());
    }

    #[test]
    fn wg_port_and_auto_failover_default_and_round_trip() {
        assert_eq!(ALLOWED_WG_PORTS, [1637, 51820, 47107]);
        assert_eq!(normalize_wg_port(47107), 47107);
        assert_eq!(normalize_wg_port(443), DEFAULT_WG_PORT);
        assert_eq!(normalize_wg_port(9999), DEFAULT_WG_PORT);

        let defaults: Persisted = serde_json::from_str(r#"{"template_path":null}"#).expect("parse");
        assert_eq!(defaults.wg_port, DEFAULT_WG_PORT);
        assert!(defaults.auto_failover);
        assert!(!defaults.kill_switch);
        assert!(!defaults.allow_lan);
        assert!(defaults.notify_on_failover);

        let custom: Persisted = serde_json::from_str(
            r#"{"wg_port":47107,"auto_failover":false,"kill_switch":true,"allow_lan":true,"notify_on_failover":false}"#,
        )
        .expect("parse");
        assert_eq!(custom.wg_port, 47107);
        assert!(!custom.auto_failover);
        assert!(custom.kill_switch);
        assert!(custom.allow_lan);
        assert!(!custom.notify_on_failover);
    }

    fn pin(id: &str, label: &str, region: &str, endpoint: &str) -> Preset {
        Preset {
            id: id.into(),
            label: label.into(),
            region: region.into(),
            endpoint: endpoint.into(),
        }
    }

    #[test]
    fn presets_default_to_none_until_pinned() {
        let parsed: Persisted = serde_json::from_str(r#"{"template_path":null}"#).expect("parse");
        assert!(parsed.presets.is_none());
    }

    #[test]
    fn presets_round_trip_through_settings() {
        let raw = r#"{"template_path":null,"presets":[{"id":"nl","label":"Netherlands","region":"3 servers","endpoint":"nl3.vpn.airdns.org:1637"}]}"#;
        let parsed: Persisted = serde_json::from_str(raw).expect("parse");
        let pins = parsed.presets.expect("presets");
        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].endpoint, "nl3.vpn.airdns.org:1637");
    }

    #[test]
    fn empty_preset_list_is_preserved() {
        let raw = r#"{"template_path":null,"presets":[]}"#;
        let parsed: Persisted = serde_json::from_str(raw).expect("parse");
        assert_eq!(parsed.presets, Some(Vec::new()));
    }

    #[test]
    fn sanitize_trims_and_keeps_order() {
        let out = sanitize_presets(vec![
            pin("nl", "  Netherlands ", " 3 servers ", " nl3.vpn.airdns.org:1637 "),
            pin("198.54.129.54", "Albali", "United States · Los Angeles", "198.54.129.54:1637"),
        ])
        .expect("sanitize");
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].label, "Netherlands");
        assert_eq!(out[0].region, "3 servers");
        assert_eq!(out[0].endpoint, "nl3.vpn.airdns.org:1637");
        assert_eq!(out[1].id, "198.54.129.54");
    }

    #[test]
    fn sanitize_drops_duplicate_endpoints() {
        let out = sanitize_presets(vec![
            pin("ch", "Switzerland", "Zurich", "ch3.vpn.airdns.org:1637"),
            pin("ch-again", "Switzerland", "Zurich", "CH3.vpn.airdns.org:1637"),
        ])
        .expect("sanitize");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "ch");
    }

    #[test]
    fn sanitize_rejects_bad_input() {
        assert!(sanitize_presets(vec![pin("x", "Nowhere", "", "no-port")]).is_err());
        assert!(sanitize_presets(vec![pin("x", "  ", "", "1.2.3.4:1637")]).is_err());
        assert!(sanitize_presets(Vec::new()).expect("empty ok").is_empty());
    }

    #[test]
    fn fingerprint_tracks_the_credentials() {
        let base = parse_conf(TEMPLATE).expect("parse");
        let routing = RoutingConfig::default();

        let mut new_key = base.clone();
        new_key.private_key = "another-private".into();
        assert_ne!(fingerprint(&base, &routing), fingerprint(&new_key, &routing));

        let mut new_address = base.clone();
        new_address.address = "10.0.0.3/32".into();
        assert_ne!(
            fingerprint(&base, &routing),
            fingerprint(&new_address, &routing)
        );

        let mut new_preshared = base.clone();
        new_preshared.preshared_key = Some("another-shared".into());
        assert_ne!(
            fingerprint(&base, &routing),
            fingerprint(&new_preshared, &routing)
        );

        let mut new_dns = base.clone();
        new_dns.dns = Some("1.1.1.1".into());
        assert_ne!(fingerprint(&base, &routing), fingerprint(&new_dns, &routing));

        let mut new_mtu = base.clone();
        new_mtu.mtu = Some(1420);
        assert_ne!(fingerprint(&base, &routing), fingerprint(&new_mtu, &routing));

        let mut new_keepalive = base.clone();
        new_keepalive.keepalive = Some(25);
        assert_ne!(
            fingerprint(&base, &routing),
            fingerprint(&new_keepalive, &routing)
        );
    }

    #[test]
    fn fingerprint_tracks_routing_and_overrides() {
        let base = parse_conf(TEMPLATE).expect("parse");
        let default_routing = RoutingConfig::default();

        let lan = RoutingConfig {
            allow_lan: true,
            ..Default::default()
        };
        assert_ne!(
            fingerprint(&base, &default_routing),
            fingerprint(&base, &lan)
        );

        let excluded = RoutingConfig {
            excluded_cidrs: vec!["100.64.0.0/10".into()],
            ..Default::default()
        };
        assert_ne!(
            fingerprint(&base, &default_routing),
            fingerprint(&base, &excluded)
        );

        let dns = RoutingConfig {
            dns_override: Some("1.1.1.1".into()),
            ..Default::default()
        };
        assert_ne!(
            fingerprint(&base, &default_routing),
            fingerprint(&base, &dns)
        );

        let mtu = RoutingConfig {
            mtu_override: Some(1420),
            ..Default::default()
        };
        assert_ne!(
            fingerprint(&base, &default_routing),
            fingerprint(&base, &mtu)
        );
    }

    #[test]
    fn rejects_control_chars_in_profile_fields() {
        let base = parse_conf(TEMPLATE).expect("parse");
        let routing = RoutingConfig::default();

        let mut bad_key = base.clone();
        bad_key.private_key.push_str("\nPostUp = evil");
        assert!(render_conf(&bad_key, "1.2.3.4:1637", &routing).is_err());

        let mut bad_addr = base.clone();
        bad_addr.address.push_str("\r\nPostUp = evil");
        assert!(render_conf(&bad_addr, "1.2.3.4:1637", &routing).is_err());

        let mut bad_dns = base.clone();
        bad_dns.dns = Some("10.128.0.1\nPostUp = evil".into());
        assert!(render_conf(&bad_dns, "1.2.3.4:1637", &routing).is_err());
    }

    #[test]
    fn fingerprint_survives_an_endpoint_edit() {
        let base = parse_conf(TEMPLATE).expect("parse");
        let routing = RoutingConfig::default();
        let moved = parse_conf(&TEMPLATE.replace(
            "earth3.vpn.airdns.org:1637",
            "198.54.129.54:1637",
        ))
        .expect("parse");

        assert_eq!(fingerprint(&base, &routing), fingerprint(&moved, &routing));
        assert_ne!(
            render_conf(&base, "1.1.1.1:1637", &routing).expect("render"),
            render_conf(&moved, "2.2.2.2:1637", &routing).expect("render")
        );
    }

    #[test]
    fn compute_allowed_ips_defaults_when_no_exclusions() {
        assert_eq!(
            compute_allowed_ips(false, &[]).expect("default"),
            "0.0.0.0/0, ::/0"
        );
    }

    #[test]
    fn compute_allowed_ips_subtracts_single_v4_and_v6_cidrs() {
        assert_eq!(
            compute_allowed_ips(false, &["128.0.0.0/1".into()]).expect("v4 half"),
            "0.0.0.0/1, ::/0"
        );
        assert_eq!(
            compute_allowed_ips(false, &["8000::/1".into()]).expect("v6 half"),
            "0.0.0.0/0, ::/1"
        );
    }

    #[test]
    fn compute_allowed_ips_allow_lan_excludes_rfc1918_and_link_local() {
        let allowed = compute_allowed_ips(true, &[]).expect("allow lan");
        let cidrs: Vec<Cidr> = allowed
            .split(',')
            .map(|part| parse_cidr(part).expect("valid output cidr"))
            .collect();

        let contains_v4 = |ip: Ipv4Addr| -> bool {
            let val = u32::from(ip);
            cidrs.iter().any(|cidr| match *cidr {
                Cidr::V4(net, prefix) => (val & mask_v4(prefix)) == net,
                Cidr::V6(_, _) => false,
            })
        };
        let contains_v6 = |ip: Ipv6Addr| -> bool {
            let val = u128::from(ip);
            cidrs.iter().any(|cidr| match *cidr {
                Cidr::V6(net, prefix) => (val & mask_v6(prefix)) == net,
                Cidr::V4(_, _) => false,
            })
        };

        // RFC1918 + link-local must be excluded
        assert!(!contains_v4(Ipv4Addr::new(10, 0, 0, 1)));
        assert!(!contains_v4(Ipv4Addr::new(10, 255, 255, 254)));
        assert!(!contains_v4(Ipv4Addr::new(172, 16, 0, 1)));
        assert!(!contains_v4(Ipv4Addr::new(172, 31, 255, 254)));
        assert!(!contains_v4(Ipv4Addr::new(192, 168, 1, 1)));
        assert!(!contains_v4(Ipv4Addr::new(169, 254, 1, 1)));
        assert!(!contains_v6("fe80::1".parse().unwrap()));

        // Public IPs and AirVPN IPv6 ULA must remain routed
        assert!(contains_v4(Ipv4Addr::new(1, 1, 1, 1)));
        assert!(contains_v4(Ipv4Addr::new(9, 255, 255, 255)));
        assert!(contains_v4(Ipv4Addr::new(11, 0, 0, 1)));
        assert!(contains_v4(Ipv4Addr::new(172, 15, 255, 255)));
        assert!(contains_v4(Ipv4Addr::new(172, 32, 0, 1)));
        assert!(contains_v4(Ipv4Addr::new(192, 167, 255, 255)));
        assert!(contains_v4(Ipv4Addr::new(192, 169, 0, 1)));
        assert!(contains_v6("2606:4700:4700::1111".parse().unwrap()));
        assert!(contains_v6("fd7d:76ee:e68f:a993::1".parse().unwrap()));
    }

    #[test]
    fn render_conf_applies_dns_mtu_and_routing_overrides() {
        let profile = parse_conf(TEMPLATE).expect("parse");
        let routing = RoutingConfig {
            allow_lan: false,
            excluded_cidrs: vec!["128.0.0.0/1".into()],
            dns_override: Some("1.1.1.1, 1.0.0.1".into()),
            mtu_override: Some(1420),
        };
        let conf = render_conf(&profile, "1.2.3.4:1637", &routing).expect("render");
        assert!(conf.contains("DNS = 1.1.1.1, 1.0.0.1\n"));
        assert!(conf.contains("MTU = 1420\n"));
        assert!(conf.contains("AllowedIPs = 0.0.0.0/1, ::/0\n"));
    }

    #[test]
    fn routing_validation_rejects_bad_inputs() {
        assert!(sanitize_routing(RoutingConfig {
            excluded_cidrs: vec!["not-a-cidr".into()],
            ..Default::default()
        })
        .is_err());
        assert!(sanitize_routing(RoutingConfig {
            excluded_cidrs: vec!["192.168.1.0/33".into()],
            ..Default::default()
        })
        .is_err());
        assert!(sanitize_routing(RoutingConfig {
            excluded_cidrs: vec!["0.0.0.0/0".into(), "::/0".into()],
            ..Default::default()
        })
        .is_err());
        assert!(sanitize_routing(RoutingConfig {
            dns_override: Some("not-an-ip".into()),
            ..Default::default()
        })
        .is_err());
        assert!(sanitize_routing(RoutingConfig {
            dns_override: Some("1.1.1.1\nPostUp = evil".into()),
            ..Default::default()
        })
        .is_err());
        assert!(sanitize_routing(RoutingConfig {
            mtu_override: Some(500),
            ..Default::default()
        })
        .is_err());
    }

    #[test]
    fn routing_fields_default_and_round_trip() {
        let defaults: Persisted = serde_json::from_str(r#"{"template_path":null}"#).expect("parse");
        assert!(!defaults.allow_lan);
        assert!(defaults.excluded_cidrs.is_empty());
        assert!(defaults.dns_override.is_none());
        assert!(defaults.mtu_override.is_none());

        let raw = r#"{"allow_lan":true,"excluded_cidrs":["100.64.0.0/10"],"dns_override":"1.1.1.1","mtu_override":1420}"#;
        let parsed: Persisted = serde_json::from_str(raw).expect("parse");
        assert!(parsed.allow_lan);
        assert_eq!(parsed.excluded_cidrs, vec!["100.64.0.0/10"]);
        assert_eq!(parsed.dns_override.as_deref(), Some("1.1.1.1"));
        assert_eq!(parsed.mtu_override, Some(1420));
    }

    #[test]
    fn profile_readiness_needs_a_key_and_a_prefixed_address() {
        let mut profile = parse_conf(TEMPLATE).expect("parse");
        assert!(profile.ready());

        profile.private_key = String::new();
        assert!(!profile.ready());

        profile.private_key = "key".into();
        profile.address = "10.0.0.2".into();
        assert!(!profile.ready());

        for invalid in [
            "",
            "   ",
            "/",
            " / ",
            "10.0.0.2/",
            "/32",
            "10.0.0.2/33",
            "10.0.0.2/+32",
            "10.0.0.2/32/24",
            "10.0.0.2/32, ",
            "fd7d::2/129",
            "10.0.0.2/32, not-an-ip/24",
        ] {
            profile.address = invalid.into();
            assert!(!profile.ready(), "expected address {invalid:?} to be invalid");
        }

        for valid in [
            "10.0.0.2/32",
            " 10.0.0.2/32 ",
            "fd7d:76ee:e68f:a993::2/128",
            "10.128.0.2/32, fd7d:76ee:e68f:a993::2/128",
        ] {
            profile.address = valid.into();
            assert!(profile.ready(), "expected address {valid:?} to be valid");
        }
    }

    #[test]
    fn launch_prefs_default_to_off() {
        let parsed: Persisted = serde_json::from_str(r#"{"template_path":null}"#).expect("parse");
        assert!(!parsed.start_minimized);
        assert!(!parsed.auto_connect);
        assert!(parsed.last_target.is_none());
    }

    #[test]
    fn last_target_round_trips() {
        let raw = r#"{"template_path":null,"last_target":{"endpoint":"1.2.3.4:1637","label":"Ain","region":"Switzerland · Zurich"}}"#;
        let parsed: Persisted = serde_json::from_str(raw).expect("parse");
        let target = parsed.last_target.expect("target");
        assert_eq!(target.endpoint, "1.2.3.4:1637");
        assert_eq!(target.label, "Ain");
    }

    #[test]
    fn zoom_is_clamped_and_rounded() {
        assert_eq!(clamp_zoom(1.0), 1.0);
        assert_eq!(clamp_zoom(0.5), ZOOM_MIN);
        assert_eq!(clamp_zoom(9.0), ZOOM_MAX);
        assert_eq!(clamp_zoom(1.103), 1.1);
        assert_eq!(clamp_zoom(f64::NAN), ZOOM_DEFAULT);
        assert_eq!(clamp_zoom(f64::INFINITY), ZOOM_MAX);
    }

    #[test]
    fn zoom_defaults_when_absent() {
        let parsed: Persisted = serde_json::from_str(r#"{"template_path":null}"#).expect("parse");
        assert!(parsed.zoom.is_none());
        assert_eq!(parsed.zoom.unwrap_or(ZOOM_DEFAULT), 1.0);
    }

    #[test]
    fn zoom_round_trips_through_settings() {
        let raw = r#"{"template_path":null,"zoom":1.1}"#;
        let parsed: Persisted = serde_json::from_str(raw).expect("parse");
        assert_eq!(parsed.zoom, Some(1.1));
    }

    #[test]
    fn sanitize_falls_back_to_endpoint_as_id() {
        let out = sanitize_presets(vec![pin("", "Ain", "Zurich", "185.156.175.66:1637")])
            .expect("sanitize");
        assert_eq!(out[0].id, "185.156.175.66:1637");
    }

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
    fn missing_settings_load_as_defaults() {
        let temp = TempDir::new("missing-settings");
        let path = temp.0.join("settings.json");

        let loaded = load_from(&path);
        assert!(loaded.zoom.is_none());
        assert!(loaded.profile.is_none());
        assert!(loaded.presets.is_none());
        assert!(!loaded.start_minimized);
        assert!(!path.exists());
    }

    #[test]
    fn corrupt_settings_are_backed_up_and_preserved() {
        let temp = TempDir::new("corrupt-settings");
        let path = temp.0.join("settings.json");
        let raw = "{\"profile\":{\"private_key\":\"secret\"";
        std::fs::write(&path, raw).expect("write corrupt");

        let loaded = load_from(&path);
        assert!(loaded.profile.is_none());
        assert!(!path.exists());
        let backup = temp.0.join("settings.json.corrupt-backup");
        assert_eq!(std::fs::read_to_string(&backup).expect("read backup"), raw);

        let next = Persisted {
            zoom: Some(1.1),
            ..Default::default()
        };
        save_to(&path, &next).expect("save after backup");
        assert_eq!(std::fs::read_to_string(&backup).expect("read backup"), raw);
        let stored: Persisted =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("read settings"))
                .expect("parse settings");
        assert_eq!(stored.zoom, Some(1.1));
    }

    #[test]
    fn an_existing_corrupt_backup_is_not_clobbered() {
        let temp = TempDir::new("second-corrupt-settings");
        let path = temp.0.join("settings.json");

        std::fs::write(&path, "first broken").expect("write first");
        let _ = load_from(&path);
        std::fs::write(&path, "second broken").expect("write second");
        let _ = load_from(&path);

        let first = temp.0.join("settings.json.corrupt-backup");
        let second = temp.0.join("settings.json.corrupt-backup.1");
        assert_eq!(
            std::fs::read_to_string(&first).expect("read first"),
            "first broken"
        );
        assert_eq!(
            std::fs::read_to_string(&second).expect("read second"),
            "second broken"
        );
    }

    #[test]
    fn save_refuses_to_overwrite_an_unpreserved_corrupt_file() {
        let temp = TempDir::new("refuse-corrupt-settings");
        let path = temp.0.join("settings.json");
        let raw = "{ not json";
        std::fs::write(&path, raw).expect("write corrupt");

        let err = save_to(&path, &Persisted::default()).unwrap_err();
        assert!(err.contains("Refusing to overwrite"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).expect("still there"), raw);
    }

    #[test]
    fn atomic_save_round_trips_without_leaving_temp_files() {
        let temp = TempDir::new("atomic-settings");
        let path = temp.0.join("settings.json");
        let mut value = Persisted {
            zoom: Some(1.1),
            start_minimized: true,
            auto_connect: true,
            presets: Some(vec![pin(
                "nl",
                "Netherlands",
                "3 servers",
                "nl3.vpn.airdns.org:1637",
            )]),
            ..Default::default()
        };

        save_to(&path, &value).expect("save");
        let loaded = load_from(&path);
        assert_eq!(loaded.zoom, Some(1.1));
        assert!(loaded.start_minimized);
        assert!(loaded.auto_connect);
        assert_eq!(loaded.presets.expect("presets").len(), 1);

        value.zoom = Some(0.9);
        save_to(&path, &value).expect("resave");
        assert_eq!(load_from(&path).zoom, Some(0.9));

        let leftovers: Vec<String> = std::fs::read_dir(&temp.0)
            .expect("read dir")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|name| name.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "left temp files: {leftovers:?}");
    }

    #[cfg(unix)]
    fn mode_of(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;

        std::fs::metadata(path)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777
    }

    #[cfg(unix)]
    #[test]
    fn runtime_conf_and_dir_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let temp = TempDir::new("runtime-perms");
        let runtime_dir = temp.0.join("runtime");
        let path = runtime_dir.join(format!("{TUNNEL_NAME}.conf"));
        let profile = parse_conf(TEMPLATE).expect("parse");
        let body = render_conf(&profile, "1.2.3.4:1637", &RoutingConfig::default()).expect("render");

        write_runtime_conf(&path, &body).expect("write runtime");
        assert!(body.contains("PrivateKey = test-private"));
        assert_eq!(mode_of(&runtime_dir), 0o700);
        assert_eq!(mode_of(&path), 0o600);

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
            .expect("loosen file");
        std::fs::set_permissions(&runtime_dir, std::fs::Permissions::from_mode(0o755))
            .expect("loosen dir");
        write_runtime_conf(&path, &body).expect("rewrite runtime");
        assert_eq!(mode_of(&runtime_dir), 0o700);
        assert_eq!(mode_of(&path), 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn saved_settings_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let temp = TempDir::new("settings-perms");
        let path = temp.0.join("settings.json");
        let mut settings = Persisted::default();
        settings.zoom = Some(1.1);

        save_to(&path, &settings).expect("save settings");
        assert_eq!(mode_of(&path), 0o600);

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("loosen");
        save_to(&path, &settings).expect("resave settings");
        assert_eq!(mode_of(&path), 0o600);
    }

    #[test]
    fn default_paths_use_expected_filenames() {
        let settings = default_settings_file();
        assert_eq!(
            settings.file_name().and_then(|n| n.to_str()),
            Some("settings.json")
        );
        let runtime = default_runtime_conf_path();
        assert_eq!(
            runtime.file_name().and_then(|n| n.to_str()),
            Some("scirocco.conf")
        );
        assert_eq!(
            runtime
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str()),
            Some("runtime")
        );
    }

    #[test]
    fn profile_and_runtime_work_without_app_handle() {
        let temp = TempDir::new("standalone-config");
        let settings_path = temp.0.join("settings.json");
        let runtime_path = temp.0.join("runtime").join("scirocco.conf");

        let parsed = parse_conf(TEMPLATE).expect("parse");
        let persisted = Persisted {
            profile: Some(parsed.clone()),
            ..Default::default()
        };
        save_to(&settings_path, &persisted).expect("save");

        let loaded = profile_from(&settings_path).expect("profile");
        assert_eq!(loaded, parsed);

        let written = write_runtime_to(
            &runtime_path,
            &loaded,
            "198.54.129.54:47107",
            &RoutingConfig::default(),
        )
        .expect("write runtime");
        assert_eq!(written, runtime_path);
        let body = std::fs::read_to_string(&runtime_path).expect("read runtime");
        assert!(body.contains("Endpoint = 198.54.129.54:47107"));
        assert!(body.contains("PrivateKey = test-private"));

        let fp = fingerprint(&loaded, &RoutingConfig::default());
        write_runtime_fingerprint(&runtime_path, &fp).expect("write fingerprint");
        assert_eq!(
            read_runtime_fingerprint(&runtime_path).as_deref(),
            Some(fp.as_str())
        );
    }

    #[test]
    fn update_settings_at_refuses_to_wipe_corrupt_settings() {
        let temp = TempDir::new("corrupt-update");
        let settings_path = temp.0.join("settings.json");
        let corrupt = "{not valid json";
        std::fs::write(&settings_path, corrupt).expect("write corrupt");

        let err = update_settings_at(&settings_path, |current| {
            current.zoom = Some(1.1);
        })
        .expect_err("must refuse to overwrite corrupt settings");
        assert!(err.contains("corrupt"), "{err}");
        assert_eq!(
            std::fs::read_to_string(&settings_path).expect("read back"),
            corrupt
        );
        assert!(!corrupt_backup_path(&settings_path).with_file_name("settings.json.corrupt-backup").exists());
    }
}
