use std::time::Duration;

use crate::model::{Server, StatusResponse};

const STATUS_URL: &str = "https://airvpn.org/api/status/";

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("AirVPN-Desktop/0.1")
        .build()
        .map_err(|e| format!("Could not build HTTP client: {e}"))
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
    #[derive(serde::Deserialize)]
    struct Ip {
        ip: String,
    }

    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .no_proxy()
        .build()
        .ok()?
        .get("https://api.ipify.org?format=json")
        .send()
        .await
        .ok()?;

    response.json::<Ip>().await.ok().map(|i| i.ip)
}
