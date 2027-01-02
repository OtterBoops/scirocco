use std::sync::OnceLock;
use std::time::Duration;

use crate::model::{Server, StatusResponse, WgProfile};

const STATUS_URL: &str = "https://airvpn.org/api/status/";
const GENERATOR_URL: &str = "https://airvpn.org/api/generator/";

static STATUS_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static IP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

#[allow(deprecated)]
pub fn ensure_tls_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn client() -> Result<&'static reqwest::Client, String> {
    if let Some(client) = STATUS_CLIENT.get() {
        return Ok(client);
    }

    ensure_tls_provider();
    let built = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("Scirocco/0.1")
        .build()
        .map_err(|e| format!("Could not build HTTP client: {e}"))?;

    Ok(STATUS_CLIENT.get_or_init(|| built))
}

fn ip_client() -> Option<&'static reqwest::Client> {
    if let Some(client) = IP_CLIENT.get() {
        return Some(client);
    }

    ensure_tls_provider();
    let built = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .no_proxy()
        .user_agent("Scirocco/0.1")
        .build()
        .ok()?;

    Some(IP_CLIENT.get_or_init(|| built))
}

pub async fn fetch_servers() -> Result<Vec<Server>, String> {
    let response = client()?
        .get(STATUS_URL)
        .send()
        .await
        .map_err(|e| format!("Could not reach airvpn.org: {e}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "airvpn.org answered with HTTP {}",
            response.status().as_u16()
        ));
    }

    let body: StatusResponse = response
        .json()
        .await
        .map_err(|e| format!("Could not parse the AirVPN server list: {e}"))?;

    let mut servers: Vec<Server> = body
        .servers
        .into_iter()
        .filter(|s| !s.ip_v4_in3.is_empty() && !s.public_name.is_empty())
        .collect();

    if servers.is_empty() {
        return Err("AirVPN returned an empty server list".into());
    }

    servers.sort_by_key(|a| a.currentload);
    Ok(servers)
}

pub async fn public_ip() -> Option<String> {
    let client = ip_client()?;

    const ENDPOINTS: [&str; 3] = [
        "https://api.ipify.org",
        "https://icanhazip.com",
        "https://ifconfig.me/ip",
    ];

    for url in ENDPOINTS {
        let Ok(response) = client.get(url).send().await else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(body) = response.text().await else {
            continue;
        };
        let trimmed = body.trim();
        if trimmed.parse::<std::net::IpAddr>().is_ok() {
            return Some(trimmed.to_string());
        }
    }

    None
}

pub fn parse_generator_response(body: &str) -> Result<WgProfile, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err("AirVPN returned an empty response".into());
    }
    if trimmed.starts_with('{') {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
            let detail = value
                .get("message")
                .or_else(|| value.get("error"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(msg) = detail {
                return Err(format!("AirVPN rejected the API request: {msg}"));
            }
            if value.get("result").and_then(|v| v.as_str()) == Some("error") {
                return Err("AirVPN rejected the API key or parameters".into());
            }
        }
    }
    crate::config::parse_conf(trimmed)
        .map_err(|e| format!("AirVPN did not return a valid WireGuard config ({e})"))
}

pub async fn fetch_wg_conf_by_api_key(
    api_key: &str,
    device: Option<&str>,
) -> Result<WgProfile, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter your AirVPN API key first.".into());
    }
    if key.chars().any(char::is_control) {
        return Err("AirVPN API key contains invalid characters.".into());
    }

    let mut params: Vec<(&str, &str)> = vec![
        ("system", if cfg!(windows) { "windows" } else { "linux" }),
        ("protocols", "wireguard_1_udp_1637"),
        ("servers", "earth"),
    ];
    let device = device.map(str::trim).filter(|d| !d.is_empty());
    if let Some(name) = device {
        if name.chars().any(char::is_control) {
            return Err("Device name contains invalid characters.".into());
        }
        params.push(("device", name));
    }

    let response = client()?
        .get(GENERATOR_URL)
        .header("API-KEY", key)
        .query(&params)
        .send()
        .await
        .map_err(|e| format!("Could not reach airvpn.org: {e}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "airvpn.org answered with HTTP {}",
            response.status().as_u16()
        ));
    }

    let body = response
        .text()
        .await
        .map_err(|e| format!("Could not read AirVPN response: {e}"))?;

    parse_generator_response(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_response_parses_valid_wireguard_conf() {
        let conf = "[Interface]\nAddress = 10.128.0.2/32\nPrivateKey = priv-key\nMTU = 1320\nDNS = 10.128.0.1\n\n[Peer]\nPublicKey = pub-key\nPresharedKey = psk\nEndpoint = earth3.vpn.airdns.org:1637\nAllowedIPs = 0.0.0.0/0, ::/0\n";
        let profile = parse_generator_response(conf).expect("valid conf");
        assert_eq!(profile.private_key, "priv-key");
        assert_eq!(profile.address, "10.128.0.2/32");
        assert_eq!(profile.preshared_key.as_deref(), Some("psk"));
    }

    #[test]
    fn generator_response_surfaces_airvpn_json_error() {
        let json = r#"{"result":"error","message":"Invalid API key"}"#;
        let err = parse_generator_response(json).unwrap_err();
        assert!(err.contains("Invalid API key"), "{err}");
    }

    #[test]
    fn generator_response_rejects_empty_body() {
        assert!(parse_generator_response("   ").is_err());
    }
}
