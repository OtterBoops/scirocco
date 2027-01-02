use std::collections::HashMap;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::model::Server;
use crate::wireguard::{self, PeerStats};
use crate::{airvpn, config, connect_inner_locked, tools, tunnel_stats, ClientState};

pub const TICK_INTERVAL: Duration = Duration::from_secs(15);
pub const GRACE_PERIOD: Duration = Duration::from_secs(30);
pub const STALE_HANDSHAKE_SECS: u64 = 180;
pub const FAILOVER_COOLDOWN: Duration = Duration::from_secs(60);
pub const FAILED_HOST_COOLDOWN: Duration = Duration::from_secs(300);
pub const SERVER_CACHE_MAX_AGE: Duration = Duration::from_secs(300);
pub const HIGH_LOAD_THRESHOLD: u32 = 85;
pub const HIGH_LOAD_DELTA: u32 = 15;
pub const HIGH_LOAD_TICKS_REQUIRED: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailoverReason {
    StaleHandshake,
    NeverHandshaked,
    HighLoad { current: u32, target: u32 },
}

impl FailoverReason {
    pub fn describe(&self) -> String {
        match self {
            Self::StaleHandshake => "stale handshake".into(),
            Self::NeverHandshaked => "no handshake".into(),
            Self::HighLoad { current, target } => {
                format!("high load {current}% -> {target}%")
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct WatchdogState {
    pub last_failover: Option<Instant>,
    pub high_load_ticks: u32,
    pub failed_hosts: HashMap<String, Instant>,
}

impl WatchdogState {
    fn prune_cooldowns(&mut self, now: Instant) {
        self.failed_hosts
            .retain(|_, failed_at| now.saturating_duration_since(*failed_at) < FAILED_HOST_COOLDOWN);
    }
}

pub fn host_of(endpoint: &str) -> Option<String> {
    let trimmed = endpoint.trim();
    if trimmed.is_empty() {
        return None;
    }
    let raw_host = if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split_once(']').map(|(h, _)| h).unwrap_or(rest)
    } else if trimmed.matches(':').count() == 1 {
        trimmed.split_once(':').map(|(h, _)| h).unwrap_or(trimmed)
    } else {
        trimmed
    };
    let host = raw_host.trim().to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

pub fn airdns_country_code(host: &str) -> Option<String> {
    let lower = host.trim().to_ascii_lowercase();
    let prefix = lower.strip_suffix(".vpn.airdns.org")?;
    let bytes = prefix.as_bytes();
    if bytes.len() < 2 {
        return None;
    }
    if !bytes[0].is_ascii_lowercase() || !bytes[1].is_ascii_lowercase() {
        return None;
    }
    if bytes.len() > 2 && !bytes[2..].iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(prefix[..2].to_string())
}

pub fn resolve_country(endpoint: &str, servers: &[Server]) -> Option<String> {
    let host = host_of(endpoint)?;
    if let Some(server) = servers
        .iter()
        .find(|s| s.ip_v4_in3.eq_ignore_ascii_case(&host))
    {
        if !server.country_code.trim().is_empty() {
            return Some(server.country_code.trim().to_ascii_lowercase());
        }
    }
    airdns_country_code(&host)
}

pub fn pick_candidate<'a>(
    current_host: &str,
    country: &str,
    servers: &'a [Server],
    cooldown_hosts: &HashMap<String, Instant>,
    now: Instant,
) -> Option<&'a Server> {
    servers
        .iter()
        .filter(|s| s.country_code.eq_ignore_ascii_case(country))
        .filter(|s| s.health.eq_ignore_ascii_case("ok"))
        .filter(|s| !s.ip_v4_in3.trim().is_empty())
        .filter(|s| !s.ip_v4_in3.eq_ignore_ascii_case(current_host))
        .filter(|s| {
            let key = s.ip_v4_in3.to_ascii_lowercase();
            cooldown_hosts
                .get(&key)
                .map(|failed_at| now.saturating_duration_since(*failed_at) >= FAILED_HOST_COOLDOWN)
                .unwrap_or(true)
        })
        .min_by_key(|s| s.currentload)
}

pub struct TickInput<'a> {
    pub connected_elapsed: Duration,
    pub connected_at_epoch: Option<u64>,
    pub stats: Option<&'a PeerStats>,
    pub handshake_age_secs: Option<u64>,
    pub current_endpoint: &'a str,
}

pub fn evaluate_tick<'a>(
    input: &TickInput<'_>,
    servers: &'a [Server],
    state: &mut WatchdogState,
    now: Instant,
) -> Option<(&'a Server, FailoverReason)> {
    state.prune_cooldowns(now);

    if input.connected_elapsed < GRACE_PERIOD {
        state.high_load_ticks = 0;
        return None;
    }

    if state
        .last_failover
        .is_some_and(|at| now.saturating_duration_since(at) < FAILOVER_COOLDOWN)
    {
        return None;
    }

    let current_host = host_of(input.current_endpoint)?;
    let country = resolve_country(input.current_endpoint, servers)?;

    if let Some(peer_stats) = input.stats {
        let effective_handshake = peer_stats.handshake_epoch.filter(|&epoch| {
            input
                .connected_at_epoch
                .map_or(true, |connected_at| epoch >= connected_at)
        });
        if effective_handshake.is_none() {
            state.high_load_ticks = 0;
            let candidate = pick_candidate(&current_host, &country, servers, &state.failed_hosts, now)?;
            return Some((candidate, FailoverReason::NeverHandshaked));
        }

        if input.handshake_age_secs.is_some_and(|age| age >= STALE_HANDSHAKE_SECS) {
            state.high_load_ticks = 0;
            let candidate = pick_candidate(&current_host, &country, servers, &state.failed_hosts, now)?;
            return Some((candidate, FailoverReason::StaleHandshake));
        }
    }

    let current_server = servers
        .iter()
        .find(|s| s.ip_v4_in3.eq_ignore_ascii_case(&current_host))?;

    if current_server.currentload >= HIGH_LOAD_THRESHOLD {
        state.high_load_ticks = state.high_load_ticks.saturating_add(1);
        if state.high_load_ticks >= HIGH_LOAD_TICKS_REQUIRED {
            let candidate = pick_candidate(&current_host, &country, servers, &state.failed_hosts, now)?;
            let max_target_load = current_server.currentload.saturating_sub(HIGH_LOAD_DELTA);
            if candidate.currentload <= max_target_load {
                return Some((
                    candidate,
                    FailoverReason::HighLoad {
                        current: current_server.currentload,
                        target: candidate.currentload,
                    },
                ));
            }
        }
    } else {
        state.high_load_ticks = 0;
    }

    None
}

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut wd = WatchdogState::default();
        loop {
            tokio::time::sleep(TICK_INTERVAL).await;

            if !config::auto_failover(&app) {
                wd.high_load_ticks = 0;
                continue;
            }

            let (gen_before, state_str, endpoint, connected_at, connected_at_epoch) = {
                let state = app.state::<ClientState>();
                let rt = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
                (
                    rt.generation,
                    rt.state.clone(),
                    rt.endpoint.clone(),
                    rt.connected_at,
                    rt.connected_at_epoch,
                )
            };

            if state_str != "connected" {
                wd.high_load_ticks = 0;
                continue;
            }
            let (Some(endpoint), Some(connected_at)) = (endpoint, connected_at) else {
                wd.high_load_ticks = 0;
                continue;
            };

            let connected_elapsed = connected_at.elapsed();
            if connected_elapsed < GRACE_PERIOD {
                wd.high_load_ticks = 0;
                continue;
            }

            let now = Instant::now();
            if wd
                .last_failover
                .is_some_and(|at| now.saturating_duration_since(at) < FAILOVER_COOLDOWN)
            {
                continue;
            }

            let worker = app.clone();
            let stats = tauri::async_runtime::spawn_blocking(move || {
                tunnel_stats(&tools(&worker), config::TUNNEL_NAME).ok()
            })
            .await
            .ok()
            .flatten();

            let Some(stats) = stats else {
                continue;
            };

            let handshake_age = wireguard::handshake_age(&stats);
            let handshake_healthy = stats.handshake_epoch.is_some()
                && handshake_age.is_some_and(|age| age < STALE_HANDSHAKE_SECS);

            let (mut servers, fetched_at) = app.state::<ClientState>().cached_servers();
            let cache_stale = fetched_at
                .map(|at| at.elapsed() >= SERVER_CACHE_MAX_AGE)
                .unwrap_or(true);

            if (handshake_healthy && cache_stale) || servers.is_empty() {
                if let Ok(fresh) = airvpn::fetch_servers().await {
                    app.state::<ClientState>().set_cached_servers(fresh.clone());
                    servers = fresh;
                }
            }

            if servers.is_empty() {
                continue;
            }

            let decision = evaluate_tick(
                &TickInput {
                    connected_elapsed,
                    connected_at_epoch,
                    stats: Some(&stats),
                    handshake_age_secs: handshake_age,
                    current_endpoint: &endpoint,
                },
                &servers,
                &mut wd,
                now,
            )
            .map(|(candidate, reason)| (candidate.clone(), reason));

            let Some((candidate, reason)) = decision else {
                continue;
            };

            let state = app.state::<ClientState>();
            let Ok(_transition) = state.transition.try_lock() else {
                continue;
            };
            let still_same = {
                let rt = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
                rt.generation == gen_before && rt.state == "connected"
            };
            if !still_same {
                continue;
            }

            if let Some(current_host) = host_of(&endpoint) {
                wd.failed_hosts.insert(current_host, now);
            }
            wd.last_failover = Some(now);
            wd.high_load_ticks = 0;

            let port = config::wg_port(&app);
            let next_endpoint = format!("{}:{port}", candidate.ip_v4_in3);
            let label = candidate.public_name.clone();
            let region = format!("{} · {}", candidate.country_name, candidate.location);

            let reason_text = reason.describe();
            let event_msg = format!(
                "Auto-failover ({reason_text}): {endpoint} -> {label} ({next_endpoint})"
            );
            eprintln!("{event_msg}");
            crate::record_event(&app, "failover", event_msg);
            crate::notify::send(
                &app,
                "Scirocco auto-failover",
                format!("Switched to {label} ({reason_text})"),
            );

            let _ = connect_inner_locked(&app, next_endpoint, label, region).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(ip: &str, name: &str, code: &str, load: u32, health: &str) -> Server {
        Server {
            public_name: name.into(),
            country_name: code.to_uppercase(),
            country_code: code.into(),
            location: "City".into(),
            continent: "EU".into(),
            users: 10,
            currentload: load,
            health: health.into(),
            ip_v4_in3: ip.into(),
            bw: 100,
            bw_max: 1000,
        }
    }

    #[test]
    fn resolves_country_from_ip_and_airdns() {
        let servers = vec![server("185.156.175.66", "Ain", "ch", 20, "ok")];
        assert_eq!(
            resolve_country("185.156.175.66:1637", &servers).as_deref(),
            Some("ch")
        );
        assert_eq!(
            resolve_country("de3.vpn.airdns.org:47107", &servers).as_deref(),
            Some("de")
        );
        assert_eq!(
            resolve_country("NL.vpn.airdns.org:51820", &servers).as_deref(),
            Some("nl")
        );
        assert_eq!(resolve_country("1.2.3.4:1637", &servers), None);
        assert_eq!(airdns_country_code("earth3.vpn.airdns.org"), None);
    }

    #[test]
    fn grace_period_suppresses_failover_and_resets_load_ticks() {
        let now = Instant::now();
        let servers = vec![
            server("1.1.1.1", "A", "ch", 95, "ok"),
            server("2.2.2.2", "B", "ch", 20, "ok"),
        ];
        let mut wd = WatchdogState {
            high_load_ticks: 1,
            ..Default::default()
        };
        let stale = PeerStats {
            endpoint: None,
            handshake_epoch: None,
            rx_bytes: 0,
            tx_bytes: 0,
        };
        let decision = evaluate_tick(
            &TickInput {
                connected_elapsed: Duration::from_secs(29),
                connected_at_epoch: None,
                stats: Some(&stale),
                handshake_age_secs: None,
                current_endpoint: "1.1.1.1:1637",
            },
            &servers,
            &mut wd,
            now,
        );
        assert!(decision.is_none());
        assert_eq!(wd.high_load_ticks, 0);
    }

    #[test]
    fn stale_handshake_triggers_failover_to_lowest_load_peer() {
        let now = Instant::now();
        let servers = vec![
            server("1.1.1.1", "A", "ch", 30, "ok"),
            server("2.2.2.2", "B", "ch", 40, "ok"),
            server("3.3.3.3", "C", "ch", 15, "ok"),
            server("4.4.4.4", "D", "de", 5, "ok"),
        ];
        let mut wd = WatchdogState::default();
        let stats = PeerStats {
            endpoint: None,
            handshake_epoch: Some(1_700_000_000),
            rx_bytes: 100,
            tx_bytes: 100,
        };
        let (candidate, reason) = evaluate_tick(
            &TickInput {
                connected_elapsed: Duration::from_secs(120),
                connected_at_epoch: None,
                stats: Some(&stats),
                handshake_age_secs: Some(STALE_HANDSHAKE_SECS),
                current_endpoint: "1.1.1.1:1637",
            },
            &servers,
            &mut wd,
            now,
        )
        .expect("should failover");
        assert_eq!(candidate.ip_v4_in3, "3.3.3.3");
        assert_eq!(reason, FailoverReason::StaleHandshake);
    }

    #[test]
    fn never_handshaked_after_grace_period_triggers_cold_failover() {
        let now = Instant::now();
        let servers = vec![
            server("1.1.1.1", "A", "us", 10, "ok"),
            server("2.2.2.2", "B", "us", 25, "ok"),
        ];
        let mut wd = WatchdogState::default();
        let stats = PeerStats {
            endpoint: None,
            handshake_epoch: None,
            rx_bytes: 0,
            tx_bytes: 0,
        };
        let (candidate, reason) = evaluate_tick(
            &TickInput {
                connected_elapsed: GRACE_PERIOD,
                connected_at_epoch: None,
                stats: Some(&stats),
                handshake_age_secs: None,
                current_endpoint: "1.1.1.1:47107",
            },
            &servers,
            &mut wd,
            now,
        )
        .expect("should failover");
        assert_eq!(candidate.ip_v4_in3, "2.2.2.2");
        assert_eq!(reason, FailoverReason::NeverHandshaked);
    }

    #[test]
    fn high_load_requires_two_ticks_and_delta() {
        let now = Instant::now();
        let servers = vec![
            server("1.1.1.1", "A", "ch", 88, "ok"),
            server("2.2.2.2", "B", "ch", 75, "ok"),
        ];
        let mut wd = WatchdogState::default();
        let healthy = PeerStats {
            endpoint: None,
            handshake_epoch: Some(1_700_000_000),
            rx_bytes: 100,
            tx_bytes: 100,
        };

        assert!(evaluate_tick(
            &TickInput {
                connected_elapsed: Duration::from_secs(120),
                connected_at_epoch: None,
                stats: Some(&healthy),
                handshake_age_secs: Some(10),
                current_endpoint: "1.1.1.1:1637",
            },
            &servers,
            &mut wd,
            now,
        )
        .is_none());
        assert_eq!(wd.high_load_ticks, 1);

        // Delta is only 13 (< 15), so still no failover
        assert!(evaluate_tick(
            &TickInput {
                connected_elapsed: Duration::from_secs(135),
                connected_at_epoch: None,
                stats: Some(&healthy),
                handshake_age_secs: Some(10),
                current_endpoint: "1.1.1.1:1637",
            },
            &servers,
            &mut wd,
            now,
        )
        .is_none());
        assert_eq!(wd.high_load_ticks, 2);

        // With a candidate at load 73 (delta == 15), failover triggers
        let servers_with_relief = vec![
            server("1.1.1.1", "A", "ch", 88, "ok"),
            server("2.2.2.2", "B", "ch", 73, "ok"),
        ];
        let (candidate, reason) = evaluate_tick(
            &TickInput {
                connected_elapsed: Duration::from_secs(150),
                connected_at_epoch: None,
                stats: Some(&healthy),
                handshake_age_secs: Some(10),
                current_endpoint: "1.1.1.1:1637",
            },
            &servers_with_relief,
            &mut wd,
            now,
        )
        .expect("should failover");
        assert_eq!(candidate.ip_v4_in3, "2.2.2.2");
        assert_eq!(
            reason,
            FailoverReason::HighLoad {
                current: 88,
                target: 73
            }
        );
    }

    #[test]
    fn cooldown_prevents_ping_pong() {
        let now = Instant::now();
        let servers = vec![
            server("1.1.1.1", "A", "ch", 90, "ok"),
            server("2.2.2.2", "B", "ch", 10, "ok"),
            server("3.3.3.3", "C", "ch", 25, "ok"),
        ];
        let mut wd = WatchdogState {
            last_failover: None,
            high_load_ticks: 0,
            failed_hosts: HashMap::from([("2.2.2.2".to_string(), now)]),
        };
        let stale = PeerStats {
            endpoint: None,
            handshake_epoch: None,
            rx_bytes: 0,
            tx_bytes: 0,
        };
        let (candidate, _) = evaluate_tick(
            &TickInput {
                connected_elapsed: Duration::from_secs(60),
                connected_at_epoch: None,
                stats: Some(&stale),
                handshake_age_secs: None,
                current_endpoint: "1.1.1.1:1637",
            },
            &servers,
            &mut wd,
            now,
        )
        .expect("should pick non-cooldown host");
        assert_eq!(candidate.ip_v4_in3, "3.3.3.3");

        wd.last_failover = Some(now);
        assert!(evaluate_tick(
            &TickInput {
                connected_elapsed: Duration::from_secs(60),
                connected_at_epoch: None,
                stats: Some(&stale),
                handshake_age_secs: None,
                current_endpoint: "1.1.1.1:1637",
            },
            &servers,
            &mut wd,
            now + Duration::from_secs(30),
        )
        .is_none());
    }

    #[test]
    fn warm_swap_ignores_previous_peer_handshake_epoch() {
        let now = Instant::now();
        let servers = vec![
            server("1.1.1.1", "A", "ch", 10, "ok"),
            server("2.2.2.2", "B", "ch", 20, "ok"),
        ];
        let mut wd = WatchdogState::default();
        // Handshake epoch is from before the swap (connected_at_epoch = 1_700_000_100)
        let old_peer_handshake = PeerStats {
            endpoint: Some("1.1.1.1:1637".into()),
            handshake_epoch: Some(1_700_000_050),
            rx_bytes: 100,
            tx_bytes: 100,
        };
        let (candidate, reason) = evaluate_tick(
            &TickInput {
                connected_elapsed: GRACE_PERIOD,
                connected_at_epoch: Some(1_700_000_100),
                stats: Some(&old_peer_handshake),
                handshake_age_secs: Some(80),
                current_endpoint: "1.1.1.1:1637",
            },
            &servers,
            &mut wd,
            now,
        )
        .expect("stale handshake from pre-swap peer should trigger NeverHandshaked");
        assert_eq!(candidate.ip_v4_in3, "2.2.2.2");
        assert_eq!(reason, FailoverReason::NeverHandshaked);
    }

    #[test]
    fn host_of_handles_ipv6_and_standard_endpoints() {
        assert_eq!(
            host_of("185.156.175.66:1637").as_deref(),
            Some("185.156.175.66")
        );
        assert_eq!(
            host_of("DE3.vpn.airdns.org:47107").as_deref(),
            Some("de3.vpn.airdns.org")
        );
        assert_eq!(
            host_of("de3.vpn.airdns.org").as_deref(),
            Some("de3.vpn.airdns.org")
        );
        assert_eq!(
            host_of("[2001:db8::1]:1637").as_deref(),
            Some("2001:db8::1")
        );
        assert_eq!(host_of("[2001:DB8::1]").as_deref(), Some("2001:db8::1"));
        assert_eq!(
            host_of(" [ 2001:db8::1 ]:1637 ").as_deref(),
            Some("2001:db8::1")
        );
        assert_eq!(host_of("2001:db8::1").as_deref(), Some("2001:db8::1"));
        assert_eq!(host_of("::1").as_deref(), Some("::1"));
        assert_eq!(host_of("[]:1637"), None);
        assert_eq!(host_of("[   ]"), None);
        assert_eq!(host_of(":1637"), None);
        assert_eq!(host_of("   "), None);
    }

    #[test]
    fn describes_failover_reasons_for_activity_log() {
        assert_eq!(FailoverReason::StaleHandshake.describe(), "stale handshake");
        assert_eq!(FailoverReason::NeverHandshaked.describe(), "no handshake");
        assert_eq!(
            FailoverReason::HighLoad {
                current: 92,
                target: 18
            }
            .describe(),
            "high load 92% -> 18%"
        );
    }
}
