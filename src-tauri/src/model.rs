use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Server {
    #[serde(default)]
    pub public_name: String,
    #[serde(default)]
    pub country_name: String,
    #[serde(default)]
    pub country_code: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub continent: String,
    #[serde(default)]
    pub users: u32,
    #[serde(default)]
    pub currentload: u32,
    #[serde(default)]
    pub health: String,
    #[serde(default)]
    pub ip_v4_in3: String,
    #[serde(default)]
    pub bw: u64,
    #[serde(default)]
    pub bw_max: u64,
}

#[derive(Debug, Deserialize)]
pub struct StatusResponse {
    #[serde(default)]
    pub servers: Vec<Server>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub label: String,
    pub region: String,
    pub endpoint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub endpoint: String,
    pub label: String,
    pub region: String,
}

impl From<Preset> for Target {
    fn from(preset: Preset) -> Self {
        Self {
            endpoint: preset.endpoint,
            label: preset.label,
            region: preset.region,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub template_path: String,
    pub template_exists: bool,
    pub tunnel_name: String,
    pub presets: Vec<Preset>,
    pub zoom: f64,
    pub last_target: Option<Target>,
    pub start_minimized: bool,
    pub auto_connect: bool,
    pub autostart: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvInfo {
    pub wireguard_exe: Option<String>,
    pub wg_exe: Option<String>,
    pub elevated: bool,
    pub service_running: bool,
    pub default_template: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TunnelSnapshot {
    pub state: String,
    pub endpoint: Option<String>,
    pub server_label: Option<String>,
    pub location: Option<String>,
    pub public_ip: Option<String>,
    pub handshake_age_secs: Option<u64>,
    pub rx_bytes: Option<u64>,
    pub tx_bytes: Option<u64>,
    pub error: Option<String>,
}

pub fn presets() -> Vec<Preset> {
    vec![
        Preset {
            id: "ch".into(),
            label: "Switzerland".into(),
            region: "Zurich".into(),
            endpoint: "ch3.vpn.airdns.org:1637".into(),
        },
        Preset {
            id: "us-east".into(),
            label: "US East".into(),
            region: "New York".into(),
            endpoint: "198.44.159.133:1637".into(),
        },
        Preset {
            id: "us-west".into(),
            label: "US West".into(),
            region: "Los Angeles".into(),
            endpoint: "198.54.129.54:1637".into(),
        },
        Preset {
            id: "bg".into(),
            label: "Bulgaria".into(),
            region: "Sofia".into(),
            endpoint: "bg3.vpn.airdns.org:1637".into(),
        },
    ]
}
