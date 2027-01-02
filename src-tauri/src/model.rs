use std::net::IpAddr;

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

pub const AIRVPN_PUBLIC_KEY: &str = "PyLCXAQT8KkM4T+dUsOQfn+Ub3pGxfGlxkIApuig+hk=";
pub const AIRVPN_DNS: &str = "10.128.0.1, fd7d:76ee:e68f:a993::1";
pub const AIRVPN_MTU: u32 = 1320;
pub const AIRVPN_ALLOWED_IPS: &str = "0.0.0.0/0, ::/0";
pub const AIRVPN_KEEPALIVE: u32 = 15;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct WgProfile {
    pub private_key: String,
    #[serde(default)]
    pub preshared_key: Option<String>,
    pub address: String,
    #[serde(default)]
    pub public_key: Option<String>,
    #[serde(default)]
    pub dns: Option<String>,
    #[serde(default)]
    pub mtu: Option<u32>,
    #[serde(default)]
    pub keepalive: Option<u32>,
}

impl WgProfile {
    pub fn has_private_key(&self) -> bool {
        !self.private_key.trim().is_empty()
    }

    pub fn has_preshared_key(&self) -> bool {
        self.preshared_key
            .as_deref()
            .map(|key| !key.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn ready(&self) -> bool {
        let address = self.address.trim();
        self.has_private_key()
            && !address.is_empty()
            && address.split(',').all(|part| is_valid_cidr(part.trim()))
    }
}

fn is_valid_cidr(entry: &str) -> bool {
    let Some((ip_str, prefix_str)) = entry.split_once('/') else {
        return false;
    };
    let Ok(addr) = ip_str.trim().parse::<IpAddr>() else {
        return false;
    };
    let prefix_str = prefix_str.trim();
    if prefix_str.is_empty() || !prefix_str.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Ok(prefix) = prefix_str.parse::<u8>() else {
        return false;
    };
    match addr {
        IpAddr::V4(_) => prefix <= 32,
        IpAddr::V6(_) => prefix <= 128,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub tunnel_name: String,
    pub presets: Vec<Preset>,
    pub zoom: f64,
    pub last_target: Option<Target>,
    pub start_minimized: bool,
    pub auto_connect: bool,
    pub autostart: bool,
    pub wg_port: u16,
    pub auto_failover: bool,
    pub kill_switch: bool,
    pub allow_lan: bool,
    pub notify_on_failover: bool,
    pub excluded_cidrs: Vec<String>,
    pub dns_override: Option<String>,
    pub mtu_override: Option<u32>,
    pub has_private_key: bool,
    pub has_preshared_key: bool,
    pub address: String,
    pub profile_ready: bool,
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
    pub kill_switch_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TunnelEvent {
    pub ts: u64,
    pub kind: String,
    pub message: String,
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
