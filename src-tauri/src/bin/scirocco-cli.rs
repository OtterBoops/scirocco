use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{exit, Command};
use std::time::Duration;

use serde::Serialize;

use scirocco_lib::model::{Preset, Server, Target, AIRVPN_PUBLIC_KEY};
use scirocco_lib::service::{self, Request};
use scirocco_lib::{airvpn, config, latency, wireguard};

#[derive(Serialize)]
struct StatusReport {
    service: &'static str,
    tunnel: &'static str,
    endpoint: Option<String>,
    handshake_age_secs: Option<u64>,
    rx_bytes: u64,
    tx_bytes: u64,
}

#[derive(Serialize)]
struct ServerRow<'a> {
    name: &'a str,
    country_code: &'a str,
    country_name: &'a str,
    location: &'a str,
    load: u32,
    health: &'a str,
    endpoint: String,
}

#[derive(Debug, PartialEq, Eq)]
struct ServersArgs {
    country: Option<String>,
    json: bool,
}

fn help() {
    println!(
        "scirocco {}\n\n\
         USAGE:\n  \
         scirocco status [--json]\n  \
         scirocco connect <preset|country|host:port|--fastest>\n  \
         scirocco disconnect\n  \
         scirocco servers [--country <code>] [--json]\n  \
         scirocco service install|uninstall|start|stop|restart|status\n  \
         scirocco upgrade [path-to-setup.exe]\n",
        env!("CARGO_PKG_VERSION")
    );
}

fn report() -> StatusReport {
    let live = service::ping();
    let stats = service::call(&Request::Show {
        name: config::TUNNEL_NAME.to_string(),
    })
    .ok()
    .and_then(|response| response.stats);

    StatusReport {
        service: if live { "running" } else { "stopped" },
        tunnel: if stats.is_some() {
            "connected"
        } else {
            "disconnected"
        },
        endpoint: stats.as_ref().and_then(|s| s.endpoint.clone()),
        handshake_age_secs: stats.as_ref().and_then(wireguard::handshake_age),
        rx_bytes: stats.as_ref().map(|s| s.rx_bytes).unwrap_or(0),
        tx_bytes: stats.as_ref().map(|s| s.tx_bytes).unwrap_or(0),
    }
}

fn status(rest: &[String]) -> i32 {
    let value = report();
    if rest.iter().any(|arg| arg == "--json") {
        match serde_json::to_string_pretty(&value) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("could not encode status: {err}");
                return 1;
            }
        }
        return 0;
    }

    println!("service   {}", value.service);
    println!("tunnel    {}", value.tunnel);
    match value.endpoint.as_deref() {
        Some(endpoint) => println!("endpoint  {endpoint}"),
        None => println!("endpoint  -"),
    }
    match value.handshake_age_secs {
        Some(age) => println!("handshake {age}s ago"),
        None => println!("handshake -"),
    }
    println!("rx        {} bytes", value.rx_bytes);
    println!("tx        {} bytes", value.tx_bytes);
    0
}

fn fetch_servers_blocking() -> Result<Vec<Server>, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("could not start async runtime: {e}"))?;
    runtime.block_on(airvpn::fetch_servers())
}

fn parse_servers_args(rest: &[String]) -> Result<ServersArgs, String> {
    let mut country = None;
    let mut json = false;
    let mut i = 0;

    while i < rest.len() {
        match rest[i].as_str() {
            "--country" | "-c" => {
                let value = rest
                    .get(i + 1)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "--country requires a country code".to_string())?;
                country = Some(value.to_string());
                i += 2;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            arg => {
                if let Some(value) = arg.strip_prefix("--country=") {
                    let trimmed = value.trim();
                    if trimmed.is_empty() {
                        return Err("--country requires a country code".to_string());
                    }
                    country = Some(trimmed.to_string());
                    i += 1;
                } else {
                    return Err(format!("unknown flag for servers: {arg}"));
                }
            }
        }
    }

    Ok(ServersArgs { country, json })
}

fn filter_servers<'a>(servers: &'a [Server], country: Option<&str>) -> Vec<&'a Server> {
    match country {
        Some(code) => {
            let needle = code.trim();
            servers
                .iter()
                .filter(|s| {
                    s.country_code.eq_ignore_ascii_case(needle)
                        || s.country_name.eq_ignore_ascii_case(needle)
                })
                .collect()
        }
        None => servers.iter().collect(),
    }
}

fn servers_cmd(rest: &[String]) -> i32 {
    let args = match parse_servers_args(rest) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("{err}");
            help();
            return 2;
        }
    };

    let servers = match fetch_servers_blocking() {
        Ok(list) => list,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };

    let filtered = filter_servers(&servers, args.country.as_deref());
    let port = config::wg_port_default();

    if args.json {
        let rows: Vec<ServerRow<'_>> = filtered
            .iter()
            .map(|s| ServerRow {
                name: &s.public_name,
                country_code: &s.country_code,
                country_name: &s.country_name,
                location: &s.location,
                load: s.currentload,
                health: &s.health,
                endpoint: format!("{}:{port}", s.ip_v4_in3),
            })
            .collect();
        match serde_json::to_string_pretty(&rows) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("could not encode servers: {err}");
                return 1;
            }
        }
        return 0;
    }

    if filtered.is_empty() {
        match args.country.as_deref() {
            Some(code) => eprintln!("no servers found for country '{code}'"),
            None => eprintln!("no servers available"),
        }
        return 1;
    }

    println!(
        "{:<16} {:<7} {:<20} {:>5}  {:<8} {}",
        "NAME", "COUNTRY", "LOCATION", "LOAD", "HEALTH", "ENDPOINT"
    );
    for s in filtered {
        println!(
            "{:<16} {:<7} {:<20} {:>4}%  {:<8} {}:{}",
            s.public_name,
            s.country_code.to_ascii_uppercase(),
            s.location,
            s.currentload,
            s.health,
            s.ip_v4_in3,
            port
        );
    }
    0
}

fn target_from_server(server: &Server, port: u16) -> Target {
    Target {
        endpoint: format!("{}:{port}", server.ip_v4_in3),
        label: server.public_name.clone(),
        region: format!("{} · {}", server.country_name, server.location),
    }
}

fn resolve_explicit_endpoint(arg: &str, presets: &[Preset]) -> Option<Target> {
    let endpoint = config::validate_endpoint(arg).ok()?;
    if let Some(preset) = presets
        .iter()
        .find(|p| p.endpoint.eq_ignore_ascii_case(&endpoint))
    {
        return Some(Target {
            endpoint,
            label: preset.label.clone(),
            region: preset.region.clone(),
        });
    }
    Some(Target {
        label: endpoint.clone(),
        region: String::new(),
        endpoint,
    })
}

fn resolve_preset(arg: &str, presets: &[Preset], port: u16) -> Option<Target> {
    let needle = arg.trim();
    let preset = presets
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(needle))
        .or_else(|| {
            presets
                .iter()
                .find(|p| p.label.eq_ignore_ascii_case(needle))
        })?;
    let endpoint = config::with_port(&preset.endpoint, port)
        .unwrap_or_else(|_| preset.endpoint.clone());
    Some(Target {
        endpoint,
        label: preset.label.clone(),
        region: preset.region.clone(),
    })
}

fn resolve_from_servers(arg: &str, servers: &[Server], port: u16) -> Option<Target> {
    let needle = arg.trim();
    let in_country: Vec<&Server> = servers
        .iter()
        .filter(|s| {
            s.country_code.eq_ignore_ascii_case(needle)
                || s.country_name.eq_ignore_ascii_case(needle)
        })
        .collect();

    if !in_country.is_empty() {
        let best = in_country
            .iter()
            .copied()
            .filter(|s| s.health.eq_ignore_ascii_case("ok"))
            .min_by_key(|s| s.currentload)
            .or_else(|| in_country.iter().copied().min_by_key(|s| s.currentload))?;
        return Some(target_from_server(best, port));
    }

    let by_name = servers
        .iter()
        .find(|s| s.public_name.eq_ignore_ascii_case(needle))?;
    Some(target_from_server(by_name, port))
}

fn fastest_probe_candidates(servers: &[Server], port: u16) -> Vec<String> {
    let mut best_by_country: Vec<&Server> = Vec::new();
    let mut seen_countries: HashSet<String> = HashSet::new();

    let mut healthy: Vec<&Server> = servers
        .iter()
        .filter(|s| s.health.eq_ignore_ascii_case("ok") && !s.ip_v4_in3.trim().is_empty())
        .collect();
    if healthy.is_empty() {
        healthy = servers
            .iter()
            .filter(|s| !s.ip_v4_in3.trim().is_empty())
            .collect();
    }
    healthy.sort_by_key(|s| s.currentload);

    for server in healthy {
        let key = server.country_code.to_ascii_lowercase();
        if seen_countries.insert(key) {
            best_by_country.push(server);
        }
    }

    best_by_country
        .into_iter()
        .map(|s| format!("{}:{port}", s.ip_v4_in3))
        .collect()
}

fn pick_fastest_server<'a>(
    servers: &'a [Server],
    rtts: &HashMap<String, u32>,
    port: u16,
) -> Option<&'a Server> {
    let healthy: Vec<&Server> = servers
        .iter()
        .filter(|s| s.health.eq_ignore_ascii_case("ok") && !s.ip_v4_in3.trim().is_empty())
        .collect();
    let pool: Vec<&Server> = if healthy.is_empty() {
        servers
            .iter()
            .filter(|s| !s.ip_v4_in3.trim().is_empty())
            .collect()
    } else {
        healthy
    };

    let by_rtt = pool
        .iter()
        .copied()
        .filter_map(|s| {
            let endpoint = format!("{}:{port}", s.ip_v4_in3);
            rtts.get(&endpoint).map(|&rtt| (s, rtt))
        })
        .min_by_key(|(s, rtt)| (*rtt, s.currentload))
        .map(|(s, _)| s);

    by_rtt.or_else(|| pool.into_iter().min_by_key(|s| s.currentload))
}

fn resolve_target(arg: &str, presets: &[Preset], port: u16) -> Result<Target, String> {
    if arg == "--fastest" {
        let servers = fetch_servers_blocking()?;
        let candidates = fastest_probe_candidates(&servers, port);
        let rtts = latency::measure(&candidates);
        let best = pick_fastest_server(&servers, &rtts, port)
            .ok_or_else(|| "no servers available".to_string())?;
        return Ok(target_from_server(best, port));
    }

    if let Some(target) = resolve_explicit_endpoint(arg, presets) {
        return Ok(target);
    }

    if let Some(target) = resolve_preset(arg, presets, port) {
        return Ok(target);
    }

    let servers = fetch_servers_blocking()?;
    resolve_from_servers(arg, &servers, port)
        .ok_or_else(|| format!("no preset, country, or server matched '{arg}'"))
}

fn tunnel_is_up() -> bool {
    service::call(&Request::Show {
        name: config::TUNNEL_NAME.to_string(),
    })
    .ok()
    .and_then(|resp| resp.into_result().ok())
    .is_some()
}

fn connect_cmd(rest: &[String]) -> i32 {
    if rest.len() != 1 {
        eprintln!("connect requires a single target: <preset|country|host:port|--fastest>");
        help();
        return 2;
    }

    if !service::ping() {
        eprintln!(
            "background service is not running (run 'scirocco service start' or 'scirocco service install')"
        );
        return 1;
    }

    let profile = match config::profile_default() {
        Some(profile) if profile.ready() => profile,
        _ => {
            eprintln!(
                "no AirVPN credentials configured; import a .conf or save keys in Scirocco Settings first"
            );
            return 1;
        }
    };

    let presets = config::presets_default();
    let port = config::wg_port_default();
    let target = match resolve_target(&rest[0], &presets, port) {
        Ok(target) => target,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };

    let routing = config::routing_config_default();
    let fingerprint = config::fingerprint(&profile, &routing);
    let conf_path = config::default_runtime_conf_path();
    let same_template =
        config::read_runtime_fingerprint(&conf_path).as_deref() == Some(fingerprint.as_str());

    let conf = match config::write_runtime_default(&profile, &target.endpoint) {
        Ok(path) => path,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };

    let _ = config::save_last_target_default(Some(target.clone()));

    let alive = tunnel_is_up();
    if alive && same_template {
        let pubkey = profile.public_key.as_deref().unwrap_or(AIRVPN_PUBLIC_KEY);
        let swapped = service::call(&Request::SetEndpoint {
            name: config::TUNNEL_NAME.to_string(),
            pubkey: pubkey.to_string(),
            endpoint: target.endpoint.clone(),
        })
        .and_then(|resp| resp.into_result());

        if swapped.is_ok() {
            println!("connected {} ({})", target.label, target.endpoint);
            return 0;
        }
    }

    if alive {
        if let Err(err) = service::call(&Request::Uninstall {
            name: config::TUNNEL_NAME.to_string(),
        })
        .and_then(|resp| resp.into_result())
        {
            eprintln!("could not remove existing tunnel: {err}");
            return 1;
        }
    }

    if let Err(err) = service::call(&Request::Install {
        conf: conf.display().to_string(),
    })
    .and_then(|resp| resp.into_result())
    {
        eprintln!("connect failed: {err}");
        return 1;
    }

    let mut up = false;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(250));
        if tunnel_is_up() {
            up = true;
            break;
        }
    }

    if !up {
        eprintln!("tunnel did not come up; check WireGuard or the background service");
        return 1;
    }

    let _ = config::write_runtime_fingerprint(&conf, &fingerprint);
    println!("connected {} ({})", target.label, target.endpoint);
    0
}

fn disconnect_cmd(rest: &[String]) -> i32 {
    if !rest.is_empty() {
        eprintln!("disconnect does not take any arguments");
        help();
        return 2;
    }

    if !service::ping() {
        eprintln!(
            "background service is not running (run 'scirocco service start' or 'scirocco service install')"
        );
        return 1;
    }

    if !tunnel_is_up() {
        let ks_active = service::call(&Request::KillSwitchStatus)
            .and_then(|resp| resp.into_result())
            .ok()
            .and_then(|resp| resp.kill_switch_active)
            .unwrap_or(false);
        if ks_active {
            if let Err(err) = service::call(&Request::SetKillSwitch {
                enabled: false,
                allow_endpoint: None,
                allow_lan: false,
            })
            .and_then(|resp| resp.into_result())
            {
                eprintln!("could not clear kill switch: {err}");
                return 1;
            }
            println!("disconnected (kill switch cleared)");
            return 0;
        }
        println!("already disconnected");
        return 0;
    }

    if let Err(err) = service::call(&Request::Uninstall {
        name: config::TUNNEL_NAME.to_string(),
    })
    .and_then(|resp| resp.into_result())
    {
        eprintln!("disconnect failed: {err}");
        return 1;
    }

    if let Err(err) = service::call(&Request::SetKillSwitch {
        enabled: false,
        allow_endpoint: None,
        allow_lan: false,
    })
    .and_then(|resp| resp.into_result())
    {
        eprintln!("tunnel removed, but failed to clear kill switch: {err}");
        return 1;
    }

    println!("disconnected");
    0
}

fn find_service_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bin_name = if cfg!(windows) {
        "scirocco-service.exe"
    } else {
        "scirocco-service"
    };
    let mut dir = exe.parent()?.to_path_buf();
    for _ in 0..3 {
        let candidate = dir.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => break,
        }
    }
    None
}

fn run_service_flag(flag: &str) -> i32 {
    let Some(service_exe) = find_service_exe() else {
        eprintln!("scirocco-service binary not found next to or above this CLI");
        return 1;
    };
    match Command::new(&service_exe).arg(flag).status() {
        Ok(status) if status.success() => 0,
        Ok(status) => status.code().unwrap_or(1),
        Err(err) => {
            eprintln!("could not run {}: {err}", service_exe.display());
            1
        }
    }
}

fn service_cmd(rest: &[String]) -> i32 {
    match rest.first().map(String::as_str) {
        Some("install") => run_service_flag("--install"),
        Some("uninstall") => run_service_flag("--uninstall"),
        Some("start") => run_service_flag("--start"),
        Some("stop") => run_service_flag("--stop"),
        Some("restart") => run_service_flag("--restart"),
        Some("status") => {
            println!(
                "{} is {}",
                service::SERVICE_NAME,
                if service::ping() { "running" } else { "not answering" }
            );
            0
        }
        _ => {
            help();
            2
        }
    }
}

fn find_installer() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent()?.to_path_buf();
    for _ in 0..2 {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    name.starts_with("Scirocco_") && name.ends_with("-setup.exe")
                })
                .map(|path| {
                    let mtime = path
                        .metadata()
                        .and_then(|meta| meta.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    (mtime, path)
                })
                .collect();
            candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            if let Some((_, found)) = candidates.pop() {
                return Some(found);
            }
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => break,
        }
    }
    None
}

fn upgrade(rest: &[String]) -> i32 {
    let installer = match rest.first() {
        Some(path) => PathBuf::from(path),
        None => match find_installer() {
            Some(path) => path,
            None => {
                eprintln!("no Scirocco setup found next to this binary - pass the path explicitly");
                return 1;
            }
        },
    };

    if !installer.is_file() {
        eprintln!("{} does not exist", installer.display());
        return 1;
    }

    println!("running {} silently", installer.display());
    match Command::new(&installer).arg("/S").status() {
        Ok(status) if status.success() => 0,
        Ok(status) => {
            eprintln!("installer exited with {status}");
            1
        }
        Err(err) => {
            eprintln!("could not run {}: {err}", installer.display());
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.split_first() {
        None => {
            help();
            0
        }
        Some((command, rest)) => match command.as_str() {
            "status" => status(rest),
            "connect" => connect_cmd(rest),
            "disconnect" => disconnect_cmd(rest),
            "servers" => servers_cmd(rest),
            "service" => service_cmd(rest),
            "upgrade" => upgrade(rest),
            "help" | "--help" | "-h" => {
                help();
                0
            }
            "--version" | "-V" => {
                println!("scirocco {}", env!("CARGO_PKG_VERSION"));
                0
            }
            other => {
                eprintln!("unknown command: {other}");
                help();
                2
            }
        },
    };
    exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(name: &str, code: &str, country: &str, ip: &str, load: u32, health: &str) -> Server {
        Server {
            public_name: name.into(),
            country_name: country.into(),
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
    fn parses_servers_flags() {
        let empty: Vec<String> = vec![];
        assert_eq!(
            parse_servers_args(&empty).unwrap(),
            ServersArgs {
                country: None,
                json: false,
            }
        );

        let args = vec!["--country".into(), "ch".into(), "--json".into()];
        assert_eq!(
            parse_servers_args(&args).unwrap(),
            ServersArgs {
                country: Some("ch".into()),
                json: true,
            }
        );

        let eq = vec!["--country=DE".into()];
        assert_eq!(
            parse_servers_args(&eq).unwrap(),
            ServersArgs {
                country: Some("DE".into()),
                json: false,
            }
        );

        assert!(parse_servers_args(&["--country".into()]).is_err());
        assert!(parse_servers_args(&["--bogus".into()]).is_err());
    }

    #[test]
    fn resolves_presets_by_id_or_label_with_configured_port() {
        let presets = scirocco_lib::model::presets();
        let by_id = resolve_preset("ch", &presets, 443).expect("by id");
        assert_eq!(by_id.endpoint, "ch3.vpn.airdns.org:443");
        assert_eq!(by_id.label, "Switzerland");

        let by_label = resolve_preset("US East", &presets, 51820).expect("by label");
        assert_eq!(by_label.endpoint, "198.44.159.133:51820");
    }

    #[test]
    fn resolves_explicit_endpoint_preserving_port() {
        let presets = scirocco_lib::model::presets();
        let custom = resolve_explicit_endpoint("10.20.30.40:2018", &presets).expect("custom");
        assert_eq!(custom.endpoint, "10.20.30.40:2018");
        assert_eq!(custom.label, "10.20.30.40:2018");

        assert!(resolve_explicit_endpoint("ch", &presets).is_none());
    }

    #[test]
    fn resolves_country_and_server_name_from_list() {
        let servers = vec![
            server("Ain", "ch", "Switzerland", "1.1.1.1", 40, "ok"),
            server("Biham", "ch", "Switzerland", "2.2.2.2", 12, "ok"),
            server("Caph", "ch", "Switzerland", "3.3.3.3", 5, "down"),
            server("Deneb", "de", "Germany", "4.4.4.4", 20, "ok"),
        ];

        let ch = resolve_from_servers("CH", &servers, 1637).expect("country code");
        assert_eq!(ch.endpoint, "2.2.2.2:1637");
        assert_eq!(ch.label, "Biham");

        let by_name = resolve_from_servers("deneb", &servers, 443).expect("server name");
        assert_eq!(by_name.endpoint, "4.4.4.4:443");
        assert_eq!(by_name.label, "Deneb");

        assert!(resolve_from_servers("zz", &servers, 1637).is_none());
    }

    #[test]
    fn picks_fastest_server_by_rtt_with_load_fallback() {
        let servers = vec![
            server("Slow", "us", "United States", "1.1.1.1", 5, "ok"),
            server("Fast", "ch", "Switzerland", "2.2.2.2", 30, "ok"),
            server("Down", "de", "Germany", "3.3.3.3", 1, "down"),
        ];

        let rtts = HashMap::from([
            ("1.1.1.1:1637".to_string(), 120),
            ("2.2.2.2:1637".to_string(), 18),
        ]);
        let fastest = pick_fastest_server(&servers, &rtts, 1637).expect("fastest");
        assert_eq!(fastest.public_name, "Fast");

        let fallback = pick_fastest_server(&servers, &HashMap::new(), 1637).expect("fallback");
        assert_eq!(fallback.public_name, "Slow");
    }

    #[test]
    fn filters_servers_by_country() {
        let servers = vec![
            server("Ain", "ch", "Switzerland", "1.1.1.1", 10, "ok"),
            server("Deneb", "de", "Germany", "2.2.2.2", 20, "ok"),
        ];
        assert_eq!(filter_servers(&servers, None).len(), 2);
        let ch = filter_servers(&servers, Some("ch"));
        assert_eq!(ch.len(), 1);
        assert_eq!(ch[0].public_name, "Ain");
    }
}
