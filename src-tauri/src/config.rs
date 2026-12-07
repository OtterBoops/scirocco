use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::model::{Preset, Target};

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

pub fn save(app: &AppHandle, value: &Persisted) -> Result<(), String> {
    let path = settings_file(app);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create config dir: {e}"))?;
    }
    let body = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(&path, body).map_err(|e| format!("Could not write settings: {e}"))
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

pub fn resolve_template(app: &AppHandle) -> (String, bool) {
    let fallback = default_template();
    let stored = load(app).template_path;

    if let Some(path) = stored {
        let exists = Path::new(&path).is_file();
        if exists {
            return (path, true);
        }
        if fallback.is_file() {
            return (fallback.display().to_string(), true);
        }
        return (path, false);
    }

    let display = fallback.display().to_string();
    let exists = fallback.is_file();
    (display, exists)
}

pub fn runtime_conf_path(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| home().join(".scirocco"))
        .join("runtime");
    dir.join(format!("{TUNNEL_NAME}.conf"))
}

pub fn read_template(path: &str) -> Result<String, String> {
    if !Path::new(path).is_file() {
        return Err(format!("Template not found at {path}"));
    }
    std::fs::read_to_string(path).map_err(|e| format!("Could not read the template: {e}"))
}

pub fn rewrite_endpoint(template: &str, endpoint: &str) -> Result<String, String> {
    let newline = if template.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(template.len() + endpoint.len());
    let mut section = String::new();
    let mut replaced = false;

    for line in template.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim();

        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_ascii_lowercase();
            out.push_str(line);
            out.push_str(newline);
            continue;
        }

        let is_endpoint = section == "[peer]"
            && trimmed
                .split_once('=')
                .map(|(key, _)| key.trim().eq_ignore_ascii_case("endpoint"))
                .unwrap_or(false);

        if is_endpoint && !replaced {
            out.push_str("Endpoint = ");
            out.push_str(endpoint);
            replaced = true;
        } else {
            out.push_str(line);
        }
        out.push_str(newline);
    }

    if !replaced {
        return Err("Template has no Endpoint line under [Peer]".into());
    }
    if !out.ends_with(newline) {
        out.push_str(newline);
    }
    Ok(out)
}

pub fn write_runtime(app: &AppHandle, template: &str, endpoint: &str) -> Result<PathBuf, String> {
    let body = rewrite_endpoint(template, endpoint)?;
    let path = runtime_conf_path(app);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create runtime directory: {e}"))?;
    }
    std::fs::write(&path, body).map_err(|e| format!("Could not write the runtime config: {e}"))?;
    Ok(path)
}

pub fn peer_public_key(template: &str) -> Option<String> {
    let mut section = String::new();

    for line in template.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_ascii_lowercase();
            continue;
        }
        if section != "[peer]" {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=') {
            if key.trim().eq_ignore_ascii_case("publickey") {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }

    None
}

pub fn fingerprint(path: &str, template: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in template.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{path}#{hash:016x}")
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
    fn swaps_only_the_endpoint() {
        let out = rewrite_endpoint(TEMPLATE, "198.54.129.54:1637").expect("rewrite");
        assert!(out.contains("Endpoint = 198.54.129.54:1637"));
        assert!(!out.contains("earth3.vpn.airdns.org"));
        assert!(out.contains("PrivateKey = test-private"));
        assert!(out.contains("PresharedKey = test-shared"));
        assert!(out.contains("AllowedIPs = 0.0.0.0/0,::/0"));
        assert_eq!(out.matches("Endpoint =").count(), 1);
    }

    #[test]
    fn keeps_crlf_templates_crlf() {
        let crlf = TEMPLATE.replace('\n', "\r\n");
        let out = rewrite_endpoint(&crlf, "185.156.175.173:1637").expect("rewrite");
        assert!(out.contains("Endpoint = 185.156.175.173:1637\r\n"));
        assert!(!out.contains("\n\n"));
    }

    #[test]
    fn refuses_template_without_endpoint() {
        let out = rewrite_endpoint("[Interface]\nPrivateKey = test\n", "1.2.3.4:1637");
        assert!(out.is_err());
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
    fn reads_the_peer_public_key() {
        let key = peer_public_key(TEMPLATE).expect("peer key");
        assert_eq!(key, "test-public");
        assert_eq!(
            peer_public_key("[Interface]\nPublicKey = wrong-section\n"),
            None
        );
        assert_eq!(peer_public_key(""), None);
    }

    #[test]
    fn fingerprint_tracks_content_and_path() {
        let base = fingerprint("C:\\a.conf", TEMPLATE);
        assert_eq!(base, fingerprint("C:\\a.conf", TEMPLATE));
        assert_ne!(base, fingerprint("C:\\b.conf", TEMPLATE));
        let edited = TEMPLATE.replace("MTU = 1320", "MTU = 1280");
        assert_ne!(edited, TEMPLATE);
        assert_ne!(base, fingerprint("C:\\a.conf", &edited));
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
}
