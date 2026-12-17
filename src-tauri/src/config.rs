use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::model::{Preset, Target, WgProfile};

pub const TUNNEL_NAME: &str = "scirocco";
const DEFAULT_TEMPLATE_FILE: &str = "AirVPN_All-servers_UDP-1637-Entry3.conf";

#[derive(Debug, Default, Serialize, Deserialize)]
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
    let mut current = load(app);
    current.last_target = target;
    save(app, &current)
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
    let mut current = load(app);
    current.start_minimized = start_minimized;
    current.auto_connect = auto_connect;
    save(app, &current)
}

pub fn zoom(app: &AppHandle) -> f64 {
    clamp_zoom(load(app).zoom.unwrap_or(ZOOM_DEFAULT))
}

pub fn save_zoom(app: &AppHandle, factor: f64) -> Result<f64, String> {
    let value = clamp_zoom(factor);
    let mut current = load(app);
    current.zoom = Some(value);
    save(app, &current)?;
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

pub fn settings_file(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| home().join(".scirocco"))
        .join("settings.json")
}

pub fn load(app: &AppHandle) -> Persisted {
    let path = settings_file(app);
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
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
    let path = settings_file(app);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create config dir: {e}"))?;
    }
    let body = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    write_private(&path, &body).map_err(|e| format!("Could not write settings: {e}"))
}

pub fn presets(app: &AppHandle) -> Vec<Preset> {
    load(app).presets.unwrap_or_else(crate::model::presets)
}

pub fn save_presets(app: &AppHandle, presets: Vec<Preset>) -> Result<(), String> {
    let mut current = load(app);
    current.presets = Some(presets);
    save(app, &current)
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
    let stored = load(app);
    if let Some(profile) = stored.profile {
        return Some(profile);
    }

    let migrated = migrate_from_template(&stored)?;
    let _ = save_profile(app, migrated.clone());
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

pub fn save_profile(app: &AppHandle, profile: WgProfile) -> Result<(), String> {
    let mut current = load(app);
    current.profile = Some(profile);
    save(app, &current)
}

pub fn runtime_conf_path(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| home().join(".scirocco"))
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

    Ok(WgProfile {
        private_key,
        preshared_key,
        address,
        public_key,
        dns,
        mtu,
        keepalive,
    })
}

pub fn render_conf(profile: &WgProfile, endpoint: &str) -> String {
    let public_key = profile
        .public_key
        .as_deref()
        .unwrap_or(crate::model::AIRVPN_PUBLIC_KEY);
    let dns = profile.dns.as_deref().unwrap_or(crate::model::AIRVPN_DNS);
    let mtu = profile.mtu.unwrap_or(crate::model::AIRVPN_MTU);
    let keepalive = profile.keepalive.unwrap_or(crate::model::AIRVPN_KEEPALIVE);

    let mut out = String::new();
    out.push_str("[Interface]\n");
    out.push_str(&format!("Address = {}\n", profile.address));
    out.push_str(&format!("PrivateKey = {}\n", profile.private_key));
    out.push_str(&format!("MTU = {mtu}\n"));
    out.push_str(&format!("DNS = {dns}\n"));
    out.push_str("\n[Peer]\n");
    out.push_str(&format!("PublicKey = {public_key}\n"));
    if let Some(preshared) = profile.preshared_key.as_deref().filter(|key| !key.is_empty()) {
        out.push_str(&format!("PresharedKey = {preshared}\n"));
    }
    out.push_str(&format!("Endpoint = {endpoint}\n"));
    out.push_str(&format!("AllowedIPs = {}\n", crate::model::AIRVPN_ALLOWED_IPS));
    out.push_str(&format!("PersistentKeepalive = {keepalive}\n"));
    out
}

pub fn fingerprint(profile: &WgProfile) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in [&profile.private_key, &profile.address] {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    for part in [profile.preshared_key.as_deref(), profile.public_key.as_deref()] {
        for byte in part.unwrap_or("").as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

pub fn write_runtime(
    app: &AppHandle,
    profile: &WgProfile,
    endpoint: &str,
) -> Result<PathBuf, String> {
    let body = render_conf(profile, endpoint);
    let path = runtime_conf_path(app);
    write_runtime_conf(&path, &body)?;
    Ok(path)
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
    let (host, port) = value
        .rsplit_once(':')
        .ok_or_else(|| "Endpoint must look like host:port".to_string())?;
    if host.is_empty() || host.contains(char::is_whitespace) {
        return Err("Endpoint host is empty".into());
    }
    if port.parse::<u16>().is_err() {
        return Err("Endpoint port is not a number".into());
    }
    Ok(value.to_string())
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
        let conf = render_conf(&profile, "1.2.3.4:1637");

        assert!(conf.contains("Endpoint = 1.2.3.4:1637"));
        assert!(conf.contains(crate::model::AIRVPN_PUBLIC_KEY));
        assert!(conf.contains("MTU = 1320"));
        assert!(conf.contains("DNS = 10.128.0.1, fd7d:76ee:e68f:a993::1"));
        assert!(conf.contains("AllowedIPs = 0.0.0.0/0, ::/0"));
        assert!(conf.contains("PersistentKeepalive = 15"));
        assert!(!conf.contains("PresharedKey"));
    }

    #[test]
    fn renders_a_parsed_conf_with_its_own_peer_key() {
        let profile = parse_conf(TEMPLATE).expect("parse");
        let conf = render_conf(&profile, "198.54.129.54:1637");
        assert!(conf.contains("PublicKey = test-public"));
        assert!(conf.contains("PresharedKey = test-shared"));
        assert!(conf.contains("Endpoint = 198.54.129.54:1637"));
    }

    #[test]
    fn endpoint_validation() {
        assert!(validate_endpoint("ch3.vpn.airdns.org:1637").is_ok());
        assert!(validate_endpoint("198.44.159.133:1637").is_ok());
        assert!(validate_endpoint("no-port").is_err());
        assert!(validate_endpoint(":1637").is_err());
        assert!(validate_endpoint("host:notaport").is_err());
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

        let mut new_key = base.clone();
        new_key.private_key = "another-private".into();
        assert_ne!(fingerprint(&base), fingerprint(&new_key));

        let mut new_address = base.clone();
        new_address.address = "10.0.0.3/32".into();
        assert_ne!(fingerprint(&base), fingerprint(&new_address));

        let mut new_preshared = base.clone();
        new_preshared.preshared_key = Some("another-shared".into());
        assert_ne!(fingerprint(&base), fingerprint(&new_preshared));
    }

    #[test]
    fn fingerprint_survives_an_endpoint_edit() {
        let base = parse_conf(TEMPLATE).expect("parse");
        let moved = parse_conf(&TEMPLATE.replace(
            "earth3.vpn.airdns.org:1637",
            "198.54.129.54:1637",
        ))
        .expect("parse");

        assert_eq!(fingerprint(&base), fingerprint(&moved));
        assert_ne!(
            render_conf(&base, "1.1.1.1:1637"),
            render_conf(&moved, "2.2.2.2:1637")
        );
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

    #[cfg(unix)]
    struct TempDir(PathBuf);

    #[cfg(unix)]
    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("scirocco-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }
    }

    #[cfg(unix)]
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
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
        let body = render_conf(&profile, "1.2.3.4:1637");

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
    fn settings_are_written_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let temp = TempDir::new("settings-perms");
        let path = temp.0.join("settings.json");
        let mut settings = Persisted::default();
        settings.zoom = Some(1.1);
        let body = serde_json::to_string_pretty(&settings).expect("serialize");

        write_private(&path, &body).expect("write settings");
        assert_eq!(mode_of(&path), 0o600);

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("loosen");
        write_private(&path, &body).expect("rewrite settings");
        assert_eq!(mode_of(&path), 0o600);
    }
}
