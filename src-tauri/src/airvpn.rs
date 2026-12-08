use std::sync::OnceLock;
use std::time::Duration;

use crate::model::{Server, StatusResponse};

const STATUS_URL: &str = "https://airvpn.org/api/status/";

static STATUS_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static IP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn client() -> Result<&'static reqwest::Client, String> {
    if let Some(client) = STATUS_CLIENT.get() {
        return Ok(client);
    }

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

    servers.sort_by(|a, b| a.currentload.cmp(&b.currentload));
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
