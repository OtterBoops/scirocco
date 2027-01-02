use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{exit, Command};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use scirocco_lib::model::{Preset, Server, Target, AIRVPN_PUBLIC_KEY};
use scirocco_lib::service::{self, Request};
use scirocco_lib::{airvpn, config, killswitch, latency, wireguard};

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
         scirocco update [--check] [--force] [path-to-setup.exe]\n",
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
        "{:<16} {:<7} {:<20} {:>5}  {:<8} ENDPOINT",
        "NAME", "COUNTRY", "LOCATION", "LOAD", "HEALTH"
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

fn kill_switch_is_active() -> bool {
    service::call(&Request::KillSwitchStatus)
        .and_then(|resp| resp.into_result())
        .ok()
        .and_then(|resp| resp.kill_switch_active)
        .unwrap_or(false)
}

fn set_kill_switch(
    enabled: bool,
    allow_endpoint: Option<String>,
    allow_lan: bool,
    require_tunnel: bool,
) -> Result<(), String> {
    service::call(&Request::SetKillSwitch {
        enabled,
        allow_endpoint,
        allow_lan,
        require_tunnel,
    })
    .and_then(|resp| resp.into_result())
    .map(|_| ())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KillSwitchGuard {
    needed: bool,
    was_active: bool,
    armed_here: bool,
}

impl KillSwitchGuard {
    fn new(ks_enabled: bool, ks_was_active: bool) -> Self {
        Self {
            needed: ks_enabled || ks_was_active,
            was_active: ks_was_active,
            armed_here: false,
        }
    }

    fn mark_armed(&mut self) {
        self.armed_here = self.armed_here || !self.was_active;
    }

    fn should_disarm_on_rollback(&self) -> bool {
        self.armed_here
    }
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

    let persisted = config::load_default();
    let presets = persisted.presets.unwrap_or_else(scirocco_lib::model::presets);
    let port = config::normalize_wg_port(persisted.wg_port);
    let ks_enabled = persisted.kill_switch;
    let allow_lan = persisted.allow_lan;
    let target = match resolve_target(&rest[0], &presets, port) {
        Ok(target) => target,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };

    let resolved_endpoint = killswitch::resolve_endpoint_ip(&target.endpoint)
        .unwrap_or_else(|_| target.endpoint.clone());

    let routing = config::routing_config_default();
    let fingerprint = config::fingerprint(&profile, &routing);
    let conf_path = config::default_runtime_conf_path();
    let same_template =
        config::read_runtime_fingerprint(&conf_path).as_deref() == Some(fingerprint.as_str());

    let conf = match config::write_runtime_default(&profile, &resolved_endpoint) {
        Ok(path) => path,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };

    let _ = config::save_last_target_default(Some(target.clone()));

    let alive = tunnel_is_up();
    let mut ks = KillSwitchGuard::new(ks_enabled, kill_switch_is_active());

    if alive && same_template {
        if ks.needed {
            if let Err(err) = set_kill_switch(
                true,
                Some(resolved_endpoint.clone()),
                allow_lan,
                true,
            ) {
                eprintln!("could not update kill switch: {err}");
                return 1;
            }
            ks.mark_armed();
        }

        let pubkey = profile.public_key.as_deref().unwrap_or(AIRVPN_PUBLIC_KEY);
        let swapped = service::call(&Request::SetEndpoint {
            name: config::TUNNEL_NAME.to_string(),
            pubkey: pubkey.to_string(),
            endpoint: resolved_endpoint.clone(),
        })
        .and_then(|resp| resp.into_result());

        if swapped.is_ok() {
            println!("connected {} ({})", target.label, resolved_endpoint);
            return 0;
        }
    }

    if ks.needed {
        if let Err(err) = set_kill_switch(
            true,
            Some(resolved_endpoint.clone()),
            allow_lan,
            false,
        ) {
            eprintln!("could not arm kill switch: {err}");
            return 1;
        }
        ks.mark_armed();
    }

    if alive {
        if let Err(err) = service::call(&Request::Uninstall {
            name: config::TUNNEL_NAME.to_string(),
        })
        .and_then(|resp| resp.into_result())
        {
            if ks.should_disarm_on_rollback() {
                let _ = set_kill_switch(false, None, false, false);
            }
            eprintln!("could not remove existing tunnel: {err}");
            return 1;
        }
    }

    if let Err(err) = service::call(&Request::Install {
        conf: conf.display().to_string(),
    })
    .and_then(|resp| resp.into_result())
    {
        if ks.should_disarm_on_rollback() {
            let _ = set_kill_switch(false, None, false, false);
        }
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
        if ks.should_disarm_on_rollback() {
            let _ = set_kill_switch(false, None, false, false);
        }
        eprintln!("tunnel did not come up; check WireGuard or the background service");
        return 1;
    }

    if ks.needed {
        if let Err(err) = set_kill_switch(
            true,
            Some(resolved_endpoint.clone()),
            allow_lan,
            true,
        ) {
            let _ = service::call(&Request::Uninstall {
                name: config::TUNNEL_NAME.to_string(),
            });
            if ks.should_disarm_on_rollback() {
                let _ = set_kill_switch(false, None, false, false);
            }
            eprintln!("could not permit tunnel traffic in kill switch: {err}");
            return 1;
        }
    }

    let _ = config::write_runtime_fingerprint(&conf, &fingerprint);
    println!("connected {} ({})", target.label, resolved_endpoint);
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
            if let Err(err) = set_kill_switch(false, None, false, false) {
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

    if let Err(err) = set_kill_switch(false, None, false, false) {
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

fn service_subcommand_flag(sub: Option<&str>) -> Option<&'static str> {
    match sub {
        Some("install") => Some("--install"),
        Some("uninstall") => Some("--uninstall"),
        Some("start") => Some("--start"),
        Some("stop") => Some("--stop"),
        Some("restart") => Some("--restart"),
        _ => None,
    }
}

fn service_cmd(rest: &[String]) -> i32 {
    let sub = rest.first().map(String::as_str);
    if sub == Some("status") {
        println!(
            "{} is {}",
            service::SERVICE_NAME,
            if service::ping() {
                "running"
            } else {
                "not answering"
            }
        );
        return 0;
    }
    match service_subcommand_flag(sub) {
        Some(flag) => run_service_flag(flag),
        None => {
            help();
            2
        }
    }
}

const RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/OtterBoops/scirocco/releases/latest";
// Matches plugins.updater.pubkey in src-tauri/tauri.conf.json
const UPDATER_PUBKEY_BASE64: &str = "RWTSQyj8VwOjVI3d/whwpiKpxCcNktv5xsdU0DQWr2aht63c2ekUYAfl";

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, PartialEq, Eq)]
struct UpdateArgs {
    check_only: bool,
    force: bool,
    local_path: Option<PathBuf>,
}

fn parse_update_args(rest: &[String]) -> Result<UpdateArgs, String> {
    let mut check_only = false;
    let mut force = false;
    let mut local_path = None;

    for arg in rest {
        match arg.as_str() {
            "--check" => check_only = true,
            "--force" | "-f" => force = true,
            other if other.starts_with('-') => return Err(format!("unknown flag: {other}")),
            path => {
                if local_path.is_some() {
                    return Err("update accepts at most one local installer path".into());
                }
                local_path = Some(PathBuf::from(path));
            }
        }
    }

    Ok(UpdateArgs {
        check_only,
        force,
        local_path,
    })
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

fn parse_prerelease(raw: &str) -> Option<Vec<&str>> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let without_build = clean.split('+').next()?;
    let (_, pre) = without_build.split_once('-')?;
    if pre.is_empty() {
        return None;
    }
    Some(pre.split('.').collect())
}

fn compare_prerelease(a: Option<&[&str]>, b: Option<&[&str]>) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    match (a, b) {
        (None, None) => Ordering::Equal,
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (Some(a_ids), Some(b_ids)) => {
            for (a_id, b_id) in a_ids.iter().zip(b_ids.iter()) {
                if a_id == b_id {
                    continue;
                }
                let a_num = !a_id.is_empty() && a_id.bytes().all(|byte| byte.is_ascii_digit());
                let b_num = !b_id.is_empty() && b_id.bytes().all(|byte| byte.is_ascii_digit());
                let ord = match (a_num, b_num) {
                    (true, true) => {
                        let a_trim = a_id.trim_start_matches('0');
                        let b_trim = b_id.trim_start_matches('0');
                        a_trim.len().cmp(&b_trim.len()).then_with(|| a_trim.cmp(b_trim))
                    }
                    (true, false) => Ordering::Less,
                    (false, true) => Ordering::Greater,
                    (false, false) => a_id.cmp(b_id),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            a_ids.len().cmp(&b_ids.len())
        }
    }
}

fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(next)) => match next.cmp(&cur) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => {
                let cur_pre = parse_prerelease(current);
                let next_pre = parse_prerelease(candidate);
                compare_prerelease(next_pre.as_deref(), cur_pre.as_deref())
                    == std::cmp::Ordering::Greater
            }
        },
        _ => candidate.trim().trim_start_matches(['v', 'V']) != current.trim(),
    }
}

fn pick_release_asset(assets: &[GithubAsset], windows: bool) -> Option<&GithubAsset> {
    if windows {
        assets
            .iter()
            .find(|a| {
                let name = a.name.to_ascii_lowercase();
                name.ends_with("-setup.exe") && name.contains("x64")
            })
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
            })
    } else {
        assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".appimage"))
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".deb"))
            })
    }
}

fn pick_signature_asset<'a>(
    assets: &'a [GithubAsset],
    target: &GithubAsset,
) -> Option<&'a GithubAsset> {
    let expected = format!("{}.sig", target.name);
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&expected))
}

fn verify_minisign_signature(pubkey_b64: &str, data: &[u8], sig_text: &str) -> Result<(), String> {
    let pk = minisign_verify::PublicKey::from_base64(pubkey_b64)
        .map_err(|e| format!("invalid embedded updater public key: {e}"))?;
    let sig = minisign_verify::Signature::decode(sig_text.trim())
        .map_err(|e| format!("invalid release signature format: {e}"))?;
    pk.verify(data, &sig, false)
        .map_err(|e| format!("release signature verification failed: {e}"))
}

async fn fetch_latest_release() -> Result<GithubRelease, String> {
    airvpn::ensure_tls_provider();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(format!("Scirocco/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("could not build HTTP client: {e}"))?;

    let response = client
        .get(RELEASES_LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("could not reach GitHub Releases: {e}"))?;

    if response.status().as_u16() == 404 {
        return Err("no published GitHub release found yet (or repository is private)".into());
    }
    if !response.status().is_success() {
        return Err(format!(
            "GitHub Releases answered with HTTP {}",
            response.status().as_u16()
        ));
    }

    response
        .json::<GithubRelease>()
        .await
        .map_err(|e| format!("could not parse GitHub release metadata: {e}"))
}

async fn download_release_bytes(asset: &GithubAsset) -> Result<Vec<u8>, String> {
    airvpn::ensure_tls_provider();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent(format!("Scirocco/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("could not build HTTP client: {e}"))?;

    let response = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|e| format!("could not download {}: {e}", asset.name))?;

    if !response.status().is_success() {
        return Err(format!(
            "download failed with HTTP {}",
            response.status().as_u16()
        ));
    }

    response
        .bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("could not read downloaded asset {}: {e}", asset.name))
}

fn is_gui_process_path(path: &str) -> bool {
    let lower = path.trim().replace('/', "\\").to_ascii_lowercase();
    lower.ends_with("\\scirocco.exe") && !lower.ends_with("\\bin\\scirocco.exe")
}

#[cfg(windows)]
fn gui_is_running() -> bool {
    let self_pid = std::process::id();
    let script = format!(
        "Get-Process -Name scirocco -ErrorAction SilentlyContinue | Where-Object {{ $_.Id -ne {self_pid} }} | ForEach-Object {{ $_.Path }}"
    );
    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .any(is_gui_process_path)
        })
        .unwrap_or(false)
}

#[cfg(windows)]
fn relaunch_gui() {
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(base) = local_app_data {
        candidates.push(base.join("Scirocco").join("Scirocco.exe"));
        candidates.push(base.join("Programs").join("Scirocco").join("Scirocco.exe"));
    }
    candidates.push(PathBuf::from(r"C:\Program Files\Scirocco\Scirocco.exe"));

    if let Some(exe) = candidates.into_iter().find(|p| p.is_file()) {
        let _ = Command::new(exe).spawn();
    }
}

fn run_local_installer(installer: &PathBuf) -> i32 {
    if !installer.is_file() {
        eprintln!("{} does not exist", installer.display());
        return 1;
    }

    #[cfg(windows)]
    let was_running = gui_is_running();

    println!("running {} silently", installer.display());
    match Command::new(installer).arg("/S").status() {
        Ok(status) if status.success() => {
            #[cfg(windows)]
            if was_running {
                relaunch_gui();
            }
            0
        }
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

fn upgrade(rest: &[String]) -> i32 {
    let args = match parse_update_args(rest) {
        Ok(args) => args,
        Err(err) => {
            eprintln!("{err}");
            help();
            return 2;
        }
    };

    if let Some(installer) = args.local_path {
        return run_local_installer(&installer);
    }

    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("could not start async runtime: {err}");
            return 1;
        }
    };

    let release = match runtime.block_on(fetch_latest_release()) {
        Ok(rel) => rel,
        Err(err) => {
            eprintln!("update check failed: {err}");
            return 1;
        }
    };

    let current = env!("CARGO_PKG_VERSION");
    let latest = release.tag_name.trim().trim_start_matches(['v', 'V']);
    let newer = is_newer_version(current, &release.tag_name);

    if !newer && !args.force {
        println!("scirocco {current} is up to date (latest: {latest})");
        return 0;
    }

    let Some(asset) = pick_release_asset(&release.assets, cfg!(windows)) else {
        eprintln!("release {} has no matching installer asset for this OS", release.tag_name);
        return 1;
    };

    if args.check_only {
        println!("update available: {current} -> {latest} ({})", asset.name);
        return 0;
    }

    let Some(sig_asset) = pick_signature_asset(&release.assets, asset) else {
        eprintln!(
            "release {} is missing signature asset {}.sig; refusing unverified update",
            release.tag_name, asset.name
        );
        return 1;
    };

    let updates_dir = config::app_local_data_dir().join("updates");
    if let Err(err) = std::fs::create_dir_all(&updates_dir) {
        eprintln!("could not create updates directory {}: {err}", updates_dir.display());
        return 1;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&updates_dir, std::fs::Permissions::from_mode(0o700));
    }
    let file_name = std::path::Path::new(&asset.name)
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new("scirocco-update"));
    let dest = updates_dir.join(file_name);

    println!("downloading {} ({})...", asset.name, release.tag_name);
    let payload = match runtime.block_on(download_release_bytes(asset)) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };
    let sig_bytes = match runtime.block_on(download_release_bytes(sig_asset)) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };
    let sig_text = match String::from_utf8(sig_bytes) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("release signature is not valid UTF-8: {err}");
            return 1;
        }
    };
    if let Err(err) = verify_minisign_signature(UPDATER_PUBKEY_BASE64, &payload, &sig_text) {
        eprintln!("{err}");
        return 1;
    }
    if let Err(err) = std::fs::write(&dest, &payload) {
        eprintln!("could not write {}: {err}", dest.display());
        return 1;
    }

    if cfg!(windows) {
        let code = run_local_installer(&dest);
        if code == 0 {
            let _ = std::fs::remove_file(&dest);
        }
        code
    } else {
        #[cfg(unix)]
        if asset.name.to_ascii_lowercase().ends_with(".appimage") {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
        }
        println!("downloaded to {}", dest.display());
        0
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
            "update" | "upgrade" => upgrade(rest),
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
        let by_id = resolve_preset("ch", &presets, 47107).expect("by id");
        assert_eq!(by_id.endpoint, "ch3.vpn.airdns.org:47107");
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

        let by_name = resolve_from_servers("deneb", &servers, 47107).expect("server name");
        assert_eq!(by_name.endpoint, "4.4.4.4:47107");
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

    #[test]
    fn parses_update_flags_and_optional_path() {
        assert_eq!(
            parse_update_args(&[]).unwrap(),
            UpdateArgs {
                check_only: false,
                force: false,
                local_path: None,
            }
        );
        assert_eq!(
            parse_update_args(&["--check".into(), "--force".into()]).unwrap(),
            UpdateArgs {
                check_only: true,
                force: true,
                local_path: None,
            }
        );
        assert_eq!(
            parse_update_args(&["C:\\Scirocco_0.2.0-setup.exe".into()]).unwrap(),
            UpdateArgs {
                check_only: false,
                force: false,
                local_path: Some(PathBuf::from("C:\\Scirocco_0.2.0-setup.exe")),
            }
        );
        assert!(parse_update_args(&["--nope".into()]).is_err());
    }

    #[test]
    fn compares_release_semver_correctly() {
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.2.0", "v0.10.0"));
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
        assert!(is_newer_version("0.1.0-rc.1", "v0.1.0"));
        assert!(!is_newer_version("0.1.0", "v0.1.0-rc.1"));
        assert!(is_newer_version("0.1.0-alpha.1", "v0.1.0-beta.1"));
        assert!(!is_newer_version("0.1.0-beta.1", "v0.1.0-alpha.1"));
        assert!(is_newer_version("0.1.0-alpha.2", "v0.1.0-alpha.10"));
        assert!(is_newer_version("0.1.0-alpha.1", "v0.1.0-alpha.beta"));
        assert!(is_newer_version("0.1.0-alpha", "v0.1.0-alpha.1"));
        assert!(!is_newer_version("0.1.0-rc.1+build.1", "v0.1.0-rc.1+build.2"));
    }

    #[test]
    fn picks_matching_platform_asset_and_skips_signatures() {
        let assets = vec![
            GithubAsset {
                name: "Scirocco_0.2.0_x64-setup.exe.sig".into(),
                browser_download_url: "https://example.com/sig".into(),
            },
            GithubAsset {
                name: "Scirocco_0.2.0_x64-setup.exe".into(),
                browser_download_url: "https://example.com/exe".into(),
            },
            GithubAsset {
                name: "Scirocco_0.2.0_amd64.AppImage".into(),
                browser_download_url: "https://example.com/appimage".into(),
            },
            GithubAsset {
                name: "Scirocco_0.2.0_amd64.deb".into(),
                browser_download_url: "https://example.com/deb".into(),
            },
        ];

        assert_eq!(
            pick_release_asset(&assets, true).unwrap().name,
            "Scirocco_0.2.0_x64-setup.exe"
        );
        assert_eq!(
            pick_release_asset(&assets, false).unwrap().name,
            "Scirocco_0.2.0_amd64.AppImage"
        );
        let win_asset = pick_release_asset(&assets, true).unwrap();
        assert_eq!(
            pick_signature_asset(&assets, win_asset).unwrap().name,
            "Scirocco_0.2.0_x64-setup.exe.sig"
        );
        let linux_asset = pick_release_asset(&assets, false).unwrap();
        assert!(pick_signature_asset(&assets, linux_asset).is_none());
    }

    #[test]
    fn minisign_verification_rejects_bad_signatures_and_validates_embedded_key() {
        assert!(minisign_verify::PublicKey::from_base64(UPDATER_PUBKEY_BASE64).is_ok());
        assert!(verify_minisign_signature(UPDATER_PUBKEY_BASE64, b"payload", "not-a-sig").is_err());
        let bogus_sig = "untrusted comment: test\nRWTSQyj8VwOjVI3dAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\ntrusted comment: test\nAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==";
        assert!(verify_minisign_signature(UPDATER_PUBKEY_BASE64, b"payload", bogus_sig).is_err());
    }

    #[test]
    fn gui_process_path_excludes_cli_binary() {
        assert!(is_gui_process_path(r"C:\Users\Otter\AppData\Local\Scirocco\Scirocco.exe"));
        assert!(is_gui_process_path(r"C:\Program Files\Scirocco\Scirocco.exe"));
        assert!(!is_gui_process_path(r"C:\Users\Otter\AppData\Local\Scirocco\bin\scirocco.exe"));
        assert!(!is_gui_process_path(r"C:\Users\Otter\AppData\Local\Scirocco\bin\Scirocco.exe"));
        assert!(!is_gui_process_path(""));
    }

    #[test]
    fn parses_servers_short_flag_and_rejects_empty_values() {
        assert_eq!(
            parse_servers_args(&["--json".into(), "-c".into(), " us ".into()]).unwrap(),
            ServersArgs {
                country: Some("us".into()),
                json: true,
            }
        );
        assert!(parse_servers_args(&["--country=".into()]).is_err());
        assert!(parse_servers_args(&["--country=   ".into()]).is_err());
        assert!(parse_servers_args(&["-c".into(), "   ".into()]).is_err());
    }

    #[test]
    fn parses_update_short_flag_and_rejects_multiple_paths() {
        assert_eq!(
            parse_update_args(&["-f".into(), "--check".into(), "setup.exe".into()]).unwrap(),
            UpdateArgs {
                check_only: true,
                force: true,
                local_path: Some(PathBuf::from("setup.exe")),
            }
        );
        assert!(parse_update_args(&["a.exe".into(), "b.exe".into()]).is_err());
    }

    #[test]
    fn filters_servers_by_country_name_case_insensitively() {
        let servers = vec![
            server("Ain", "ch", "Switzerland", "1.1.1.1", 10, "ok"),
            server("Deneb", "de", "Germany", "2.2.2.2", 20, "ok"),
        ];
        let matched = filter_servers(&servers, Some(" switzerland "));
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].public_name, "Ain");
        assert!(filter_servers(&servers, Some("Antarctica")).is_empty());
    }

    #[test]
    fn resolves_explicit_endpoint_adopting_matching_preset_metadata() {
        let presets = scirocco_lib::model::presets();
        let matched = resolve_explicit_endpoint("CH3.VPN.AIRDNS.ORG:1637", &presets)
            .expect("preset endpoint");
        assert_eq!(matched.label, "Switzerland");
        assert_eq!(matched.region, "Zurich");
        assert!(resolve_explicit_endpoint("10.0.0.1:notaport", &presets).is_none());
    }

    #[test]
    fn resolves_from_servers_by_country_name_and_unhealthy_fallback() {
        let servers = vec![
            server("BrokenHigh", "jp", "Japan", "1.1.1.1", 60, "down"),
            server("BrokenLow", "jp", "Japan", "2.2.2.2", 15, "down"),
            server("Healthy", "de", "Germany", "3.3.3.3", 25, "ok"),
        ];

        let jp = resolve_from_servers(" japan ", &servers, 51820).expect("fallback to unhealthy");
        assert_eq!(jp.label, "BrokenLow");
        assert_eq!(jp.endpoint, "2.2.2.2:51820");

        let de = resolve_from_servers("Germany", &servers, 1637).expect("by country name");
        assert_eq!(de.label, "Healthy");
    }

    #[test]
    fn fastest_probe_candidates_picks_lowest_load_per_country_with_fallbacks() {
        let servers = vec![
            server("HighCH", "CH", "Switzerland", "1.1.1.1", 40, "ok"),
            server("LowCH", "ch", "Switzerland", "2.2.2.2", 10, "ok"),
            server("BlankIP", "nl", "Netherlands", "   ", 1, "ok"),
            server("DownDE", "de", "Germany", "3.3.3.3", 5, "down"),
            server("OkUS", "us", "United States", "4.4.4.4", 20, "ok"),
        ];
        let candidates = fastest_probe_candidates(&servers, 1637);
        assert_eq!(candidates, vec!["2.2.2.2:1637", "4.4.4.4:1637"]);

        // Falls back to unhealthy servers if no healthy server has an IP
        let unhealthy_only = vec![
            server("DownA", "de", "Germany", "3.3.3.3", 30, "down"),
            server("DownB", "de", "Germany", "5.5.5.5", 12, "down"),
        ];
        assert_eq!(
            fastest_probe_candidates(&unhealthy_only, 47107),
            vec!["5.5.5.5:47107"]
        );
    }

    #[test]
    fn pick_fastest_server_tiebreaks_by_load_and_handles_empty_or_unhealthy_pools() {
        let servers = vec![
            server("Busy", "us", "United States", "1.1.1.1", 50, "ok"),
            server("Idle", "ch", "Switzerland", "2.2.2.2", 10, "ok"),
            server("DownFast", "de", "Germany", "3.3.3.3", 1, "down"),
        ];
        let rtts = HashMap::from([
            ("1.1.1.1:1637".to_string(), 20),
            ("2.2.2.2:1637".to_string(), 20),
            ("3.3.3.3:1637".to_string(), 5),
        ]);
        let picked = pick_fastest_server(&servers, &rtts, 1637).expect("tiebreak");
        assert_eq!(picked.public_name, "Idle");

        let unhealthy = vec![server("DownOnly", "de", "Germany", "3.3.3.3", 10, "down")];
        assert_eq!(
            pick_fastest_server(&unhealthy, &rtts, 1637)
                .expect("unhealthy fallback")
                .public_name,
            "DownOnly"
        );
        assert!(pick_fastest_server(&[], &rtts, 1637).is_none());
    }

    #[test]
    fn parse_semver_handles_prerelease_two_part_and_fallback_comparison() {
        assert_eq!(parse_semver("v1.2.3-rc.1"), Some((1, 2, 3)));
        assert_eq!(parse_semver("V2.4+build.9"), Some((2, 4, 0)));
        assert_eq!(parse_semver("not-a-version"), None);
        assert!(is_newer_version("0.1.0", "custom-tag"));
        assert!(!is_newer_version("custom-tag", "vcustom-tag"));
    }

    #[test]
    fn pick_release_asset_falls_back_to_generic_exe_and_deb() {
        let win_fallback = vec![GithubAsset {
            name: "Scirocco_0.2.0-setup.exe".into(),
            browser_download_url: "https://example.com/setup.exe".into(),
        }];
        assert_eq!(
            pick_release_asset(&win_fallback, true).unwrap().name,
            "Scirocco_0.2.0-setup.exe"
        );

        let linux_fallback = vec![GithubAsset {
            name: "Scirocco_0.2.0_amd64.deb".into(),
            browser_download_url: "https://example.com/app.deb".into(),
        }];
        assert_eq!(
            pick_release_asset(&linux_fallback, false).unwrap().name,
            "Scirocco_0.2.0_amd64.deb"
        );
        assert!(pick_release_asset(&linux_fallback, true).is_none());
    }

    #[test]
    fn kill_switch_guard_only_disarms_on_rollback_when_armed_here() {
        // Kill switch disabled and inactive: never needed, never disarms
        let off = KillSwitchGuard::new(false, false);
        assert!(!off.needed);
        assert!(!off.should_disarm_on_rollback());

        // Kill switch enabled, was inactive: armed here -> rollback must disarm
        let mut newly_armed = KillSwitchGuard::new(true, false);
        assert!(newly_armed.needed);
        assert!(!newly_armed.should_disarm_on_rollback());
        newly_armed.mark_armed();
        assert!(newly_armed.should_disarm_on_rollback());

        // Kill switch already active before connect: rollback must NOT disarm existing lock
        let mut pre_existing = KillSwitchGuard::new(false, true);
        assert!(pre_existing.needed);
        pre_existing.mark_armed();
        assert!(!pre_existing.should_disarm_on_rollback());
    }

    #[test]
    fn service_subcommand_flag_maps_all_lifecycle_actions() {
        assert_eq!(service_subcommand_flag(Some("install")), Some("--install"));
        assert_eq!(
            service_subcommand_flag(Some("uninstall")),
            Some("--uninstall")
        );
        assert_eq!(service_subcommand_flag(Some("start")), Some("--start"));
        assert_eq!(service_subcommand_flag(Some("stop")), Some("--stop"));
        assert_eq!(service_subcommand_flag(Some("restart")), Some("--restart"));
        assert_eq!(service_subcommand_flag(Some("status")), None);
        assert_eq!(service_subcommand_flag(Some("bogus")), None);
        assert_eq!(service_subcommand_flag(None), None);
    }
}
