pub mod airvpn;
pub mod config;
pub mod killswitch;
pub mod latency;
pub mod model;
mod notify;
mod tray;
pub mod service;
mod watchdog;
pub mod wireguard;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager};

use crate::model::{EnvInfo, Preset, Server, Settings, Target, TunnelEvent, TunnelSnapshot};
use crate::wireguard::{PeerStats, Tools};

pub(crate) const MAX_EVENTS: usize = 100;

const NO_BACKEND: &str = "The background service is not running and this app is not elevated. \
Enable the background service once (one-time UAC) to connect without further prompts.";

#[derive(Debug, Clone, Default)]
struct Runtime {
    state: String,
    endpoint: Option<String>,
    server_label: Option<String>,
    location: Option<String>,
    public_ip: Option<String>,
    error: Option<String>,
    target: Option<Target>,
    template: Option<String>,
    connected_at: Option<Instant>,
    connected_at_epoch: Option<u64>,
    generation: u64,
    kill_switch_active: bool,
}

#[derive(Default)]
pub struct ClientState {
    runtime: Mutex<Runtime>,
    transition: tokio::sync::Mutex<()>,
    servers: Mutex<Vec<Server>>,
    servers_fetched_at: Mutex<Option<Instant>>,
    events: Mutex<VecDeque<TunnelEvent>>,
}

impl ClientState {
    fn snapshot(&self) -> TunnelSnapshot {
        let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        TunnelSnapshot {
            state: if rt.state.is_empty() {
                "disconnected".into()
            } else {
                rt.state.clone()
            },
            endpoint: rt.endpoint.clone(),
            server_label: rt.server_label.clone(),
            location: rt.location.clone(),
            public_ip: rt.public_ip.clone(),
            handshake_age_secs: None,
            rx_bytes: None,
            tx_bytes: None,
            error: rt.error.clone(),
            kill_switch_active: rt.kill_switch_active,
        }
    }

    fn update(&self, f: impl FnOnce(&mut Runtime)) {
        let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut rt);
    }

    fn generation(&self) -> u64 {
        let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        rt.generation
    }

    fn next_generation(&self) -> u64 {
        let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        rt.generation = rt.generation.wrapping_add(1);
        rt.generation
    }

    fn template_matches(&self, fingerprint: &str) -> bool {
        let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        rt.template.as_deref() == Some(fingerprint)
    }

    pub(crate) fn last_target(&self) -> Option<Target> {
        let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        rt.target.clone()
    }

    pub(crate) fn cached_servers(&self) -> (Vec<Server>, Option<Instant>) {
        let servers = self.servers.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let fetched_at = *self.servers_fetched_at.lock().unwrap_or_else(|e| e.into_inner());
        (servers, fetched_at)
    }

    pub(crate) fn set_cached_servers(&self, servers: Vec<Server>) {
        *self.servers.lock().unwrap_or_else(|e| e.into_inner()) = servers;
        *self.servers_fetched_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }

    fn push_event(&self, kind: impl Into<String>, message: impl Into<String>) -> TunnelEvent {
        let event = TunnelEvent {
            ts: now_ms(),
            kind: kind.into(),
            message: message.into(),
        };
        let mut log = self.events.lock().unwrap_or_else(|e| e.into_inner());
        while log.len() >= MAX_EVENTS {
            log.pop_front();
        }
        log.push_back(event.clone());
        event
    }

    fn events(&self) -> Vec<TunnelEvent> {
        let log = self.events.lock().unwrap_or_else(|e| e.into_inner());
        log.iter().cloned().collect()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn record_event(
    app: &AppHandle,
    kind: &str,
    message: impl Into<String>,
) -> TunnelEvent {
    let event = app.state::<ClientState>().push_event(kind, message);
    let _ = app.emit("tunnel://event", &event);
    event
}

fn emit(app: &AppHandle, snapshot: &TunnelSnapshot) {
    let _ = app.emit("tunnel://state", snapshot);
    refresh_tray(app);
}

fn refresh_tray(app: &AppHandle) {
    let snapshot = app.state::<ClientState>().snapshot();
    if let Err(err) = tray::refresh(app, &snapshot.state, snapshot.server_label.as_deref()) {
        eprintln!("tray refresh failed: {err}");
    }
}

fn tools(app: &AppHandle) -> Tools {
    let root = app.path().resource_dir().ok();
    Tools::resolve(root.as_deref())
}

fn install_tunnel(tools: &Tools, conf: &Path) -> Result<(), String> {
    if service::ping() {
        return service::call(&service::Request::Install {
            conf: conf.display().to_string(),
        })?
        .into_result()
        .map(|_| ());
    }
    if wireguard::is_elevated() {
        return wireguard::install(tools, conf);
    }
    Err(NO_BACKEND.into())
}

fn uninstall_tunnel(tools: &Tools, name: &str) -> Result<(), String> {
    if service::ping() {
        return service::call(&service::Request::Uninstall {
            name: name.to_string(),
        })?
        .into_result()
        .map(|_| ());
    }
    if wireguard::is_elevated() {
        return wireguard::uninstall(tools, name);
    }
    Err(NO_BACKEND.into())
}

fn set_endpoint_via(tools: &Tools, pubkey: &str, endpoint: &str) -> Result<(), String> {
    if service::ping() {
        return service::call(&service::Request::SetEndpoint {
            name: config::TUNNEL_NAME.to_string(),
            pubkey: pubkey.to_string(),
            endpoint: endpoint.to_string(),
        })?
        .into_result()
        .map(|_| ());
    }
    if wireguard::is_elevated() {
        return wireguard::set_endpoint(tools, config::TUNNEL_NAME, pubkey, endpoint);
    }
    Err(NO_BACKEND.into())
}

fn set_kill_switch_via(
    enabled: bool,
    allow_endpoint: Option<String>,
    allow_lan: bool,
    require_tunnel: bool,
) -> Result<(), String> {
    if service::ping() {
        return service::call(&service::Request::SetKillSwitch {
            enabled,
            allow_endpoint,
            allow_lan,
            require_tunnel,
        })?
        .into_result()
        .map(|_| ());
    }
    if wireguard::is_elevated() {
        return killswitch::set_with_options(
            enabled,
            allow_endpoint.as_deref(),
            allow_lan,
            require_tunnel,
        );
    }
    Err(NO_BACKEND.into())
}

fn kill_switch_active_via() -> bool {
    if service::ping() {
        return service::call(&service::Request::KillSwitchStatus)
            .ok()
            .and_then(|resp| resp.into_result().ok())
            .and_then(|resp| resp.kill_switch_active)
            .unwrap_or(false);
    }
    if wireguard::is_elevated() {
        return killswitch::is_active();
    }
    false
}

fn spawn_ip_lookup(app: AppHandle, generation: u64, initial_delay_ms: u64) {
    tauri::async_runtime::spawn(async move {
        for delay_ms in [initial_delay_ms, 1000, 2000, 3000] {
            if delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            if app.state::<ClientState>().generation() != generation {
                return;
            }
            let Some(ip) = airvpn::public_ip().await else {
                continue;
            };
            let state = app.state::<ClientState>();
            let mut applied = false;
            state.update(|rt| {
                let stable = rt.state.is_empty()
                    || matches!(rt.state.as_str(), "connected" | "disconnected");
                if rt.generation == generation && stable {
                    rt.public_ip = Some(ip);
                    applied = true;
                }
            });
            if applied {
                emit(&app, &state.snapshot());
            }
            return;
        }
    });
}

fn tunnel_stats(tools: &Tools, name: &str) -> Result<PeerStats, String> {
    if service::ping() {
        let response = service::call(&service::Request::Show {
            name: name.to_string(),
        })?;
        return response
            .into_result()?
            .stats
            .ok_or_else(|| "the service returned no stats".to_string());
    }
    wireguard::show(tools, name)
}

async fn connect_inner(
    app: AppHandle,
    endpoint: String,
    label: String,
    region: String,
) -> TunnelSnapshot {
    let state = app.state::<ClientState>();
    let _transition = state.transition.lock().await;
    connect_inner_locked(&app, endpoint, label, region).await
}

pub(crate) async fn connect_inner_locked(
    app: &AppHandle,
    endpoint: String,
    label: String,
    region: String,
) -> TunnelSnapshot {
    let state = app.state::<ClientState>();
    let generation = state.next_generation();

    let endpoint = match config::with_port(&endpoint, config::wg_port(app)) {
        Ok(value) => value,
        Err(err) => return fail(app, err),
    };
    let resolved_endpoint = {
        let ep = endpoint.clone();
        tauri::async_runtime::spawn_blocking(move || killswitch::resolve_endpoint_ip(&ep))
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_else(|| endpoint.clone())
    };

    let profile = match config::profile(app) {
        Some(profile) if profile.ready() => profile,
        _ => {
            return fail(
                app,
                "No AirVPN credentials yet. Open Settings and import a .conf or paste your keys."
                    .into(),
            )
        }
    };

    let routing = config::routing_config(app);
    let fingerprint = config::fingerprint(&profile, &routing);
    let peer_key = Some(
        profile
            .public_key
            .clone()
            .unwrap_or_else(|| crate::model::AIRVPN_PUBLIC_KEY.to_string()),
    );
    let same_template = state.template_matches(&fingerprint);

    state.update(|rt| {
        rt.state = "connecting".into();
        rt.error = None;
        rt.endpoint = Some(endpoint.clone());
        rt.server_label = Some(label.clone());
        rt.location = Some(region.clone());
        rt.public_ip = None;
        rt.target = Some(Target {
            endpoint: endpoint.clone(),
            label: label.clone(),
            region: region.clone(),
        });
    });
    if let Some(target) = state.last_target() {
        let _ = config::save_last_target(app, Some(target));
    }
    emit(app, &state.snapshot());

    let conf = match config::write_runtime(app, &profile, &resolved_endpoint, &routing) {
        Ok(path) => path,
        Err(err) => return fail(app, err),
    };

    let probe_worker = app.clone();
    let alive = tauri::async_runtime::spawn_blocking(move || {
        tunnel_stats(&tools(&probe_worker), config::TUNNEL_NAME).is_ok()
    })
    .await
    .unwrap_or(false);

    let ks_enabled = config::kill_switch(app);
    let allow_lan = config::allow_lan(app);
    let ks_was_active = {
        let rt = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
        rt.kill_switch_active
    };
    let mut ks_armed_here = false;

    if alive && same_template {
        if let Some(pubkey) = peer_key {
            if ks_enabled {
                let ks_endpoint = resolved_endpoint.clone();
                let ks_res = tauri::async_runtime::spawn_blocking(move || {
                    set_kill_switch_via(true, Some(ks_endpoint), allow_lan, true)
                })
                .await
                .unwrap_or_else(|e| Err(format!("Kill switch worker failed: {e}")));
                if let Err(err) = ks_res {
                    return fail(app, err);
                }
                ks_armed_here = !ks_was_active;
                state.update(|rt| rt.kill_switch_active = true);
            }

            let swap_worker = app.clone();
            let swap_endpoint = resolved_endpoint.clone();
            let swapped = tauri::async_runtime::spawn_blocking(move || {
                set_endpoint_via(&tools(&swap_worker), &pubkey, &swap_endpoint)
            })
            .await
            .unwrap_or_else(|e| Err(format!("Tunnel worker failed: {e}")));

            if swapped.is_ok() {
                let _ = config::write_runtime_fingerprint(&conf, &fingerprint);
                state.update(|rt| {
                    rt.state = "connected".into();
                    rt.error = None;
                    rt.endpoint = Some(resolved_endpoint.clone());
                    rt.template = Some(fingerprint.clone());
                    rt.connected_at = Some(Instant::now());
                    rt.connected_at_epoch = Some(now_secs());
                });
                record_event(
                    app,
                    "connect",
                    format!("Switched to {label} ({region}) via {resolved_endpoint}"),
                );
                let snapshot = state.snapshot();
                emit(app, &snapshot);
                spawn_ip_lookup(app.clone(), generation, 500);
                return snapshot;
            }
        }
    }

    if ks_enabled {
        let ks_endpoint = resolved_endpoint.clone();
        let ks_res = tauri::async_runtime::spawn_blocking(move || {
            set_kill_switch_via(true, Some(ks_endpoint), allow_lan, false)
        })
        .await
        .unwrap_or_else(|e| Err(format!("Kill switch worker failed: {e}")));
        if let Err(err) = ks_res {
            return fail(app, err);
        }
        ks_armed_here = ks_armed_here || !ks_was_active;
        state.update(|rt| rt.kill_switch_active = true);
    }

    let worker = app.clone();
    let conf_for_install = conf.clone();
    let installed = tauri::async_runtime::spawn_blocking(move || {
        let tools = tools(&worker);
        if tunnel_stats(&tools, config::TUNNEL_NAME).is_ok() {
            uninstall_tunnel(&tools, config::TUNNEL_NAME)?;
        }
        install_tunnel(&tools, &conf_for_install)
    })
    .await
    .unwrap_or_else(|e| Err(format!("Tunnel worker failed: {e}")));

    if let Err(err) = installed {
        if ks_armed_here {
            let active = tauri::async_runtime::spawn_blocking(|| {
                let _ = set_kill_switch_via(false, None, false, false);
                kill_switch_active_via()
            })
            .await
            .unwrap_or(false);
            state.update(|rt| rt.kill_switch_active = active);
        }
        return fail(app, err);
    }

    let mut up = false;
    for _ in 0..8 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let worker = app.clone();
        if let Ok(Ok(_)) = tauri::async_runtime::spawn_blocking(move || {
            tunnel_stats(&tools(&worker), config::TUNNEL_NAME)
        })
        .await
        {
            up = true;
            break;
        }
    }

    if !up {
        if ks_armed_here {
            let active = tauri::async_runtime::spawn_blocking(|| {
                let _ = set_kill_switch_via(false, None, false, false);
                kill_switch_active_via()
            })
            .await
            .unwrap_or(false);
            state.update(|rt| rt.kill_switch_active = active);
        }
        return fail(
            app,
            "The tunnel did not come up. Check the WireGuard service or the background service."
                .into(),
        );
    }

    if ks_enabled {
        let ks_endpoint = resolved_endpoint.clone();
        let ks_res = tauri::async_runtime::spawn_blocking(move || {
            set_kill_switch_via(true, Some(ks_endpoint), allow_lan, true)
        })
        .await
        .unwrap_or_else(|e| Err(format!("Kill switch worker failed: {e}")));
        if let Err(err) = ks_res {
            let cleanup_worker = app.clone();
            let active = tauri::async_runtime::spawn_blocking(move || {
                let _ = uninstall_tunnel(&tools(&cleanup_worker), config::TUNNEL_NAME);
                if ks_armed_here {
                    let _ = set_kill_switch_via(false, None, false, false);
                }
                kill_switch_active_via()
            })
            .await
            .unwrap_or(false);
            state.update(|rt| rt.kill_switch_active = active);
            return fail(app, err);
        }
        state.update(|rt| rt.kill_switch_active = true);
    }

    let _ = config::write_runtime_fingerprint(&conf, &fingerprint);
    state.update(|rt| {
        rt.state = "connected".into();
        rt.error = None;
        rt.endpoint = Some(resolved_endpoint.clone());
        rt.template = Some(fingerprint);
        rt.connected_at = Some(Instant::now());
        rt.connected_at_epoch = Some(now_secs());
    });
    record_event(
        app,
        "connect",
        format!("Connected to {label} ({region}) via {resolved_endpoint}"),
    );
    let snapshot = state.snapshot();
    emit(app, &snapshot);
    spawn_ip_lookup(app.clone(), generation, 0);

    snapshot
}

fn fail_state(state: &ClientState, message: String) -> (TunnelSnapshot, TunnelEvent) {
    let event = state.push_event("error", message.clone());
    state.update(|rt| {
        rt.state = "error".into();
        rt.error = Some(message);
        rt.public_ip = None;
        rt.connected_at = None;
        rt.connected_at_epoch = None;
    });
    (state.snapshot(), event)
}

fn fail(app: &AppHandle, message: String) -> TunnelSnapshot {
    let state = app.state::<ClientState>();
    let (snapshot, event) = fail_state(&state, message);
    let _ = app.emit("tunnel://event", &event);
    emit(app, &snapshot);
    snapshot
}

async fn disconnect_inner(app: AppHandle) -> TunnelSnapshot {
    let state = app.state::<ClientState>();
    let _transition = state.transition.lock().await;
    let generation = state.next_generation();
    let prev_label = state.snapshot().server_label;

    state.update(|rt| {
        rt.state = "disconnecting".into();
        rt.error = None;
    });
    emit(&app, &state.snapshot());

    let worker = app.clone();
    let removed = tauri::async_runtime::spawn_blocking(move || {
        uninstall_tunnel(&tools(&worker), config::TUNNEL_NAME)
    })
    .await
    .unwrap_or_else(|e| Err(format!("Tunnel worker failed: {e}")));

    match removed {
        Ok(()) => {
            let unlocked = tauri::async_runtime::spawn_blocking(|| {
                let _ = set_kill_switch_via(false, None, false, false);
                kill_switch_active_via()
            })
            .await
            .unwrap_or(false);
            state.update(|rt| {
                rt.state = "disconnected".into();
                rt.error = None;
                rt.public_ip = None;
                rt.endpoint = None;
                rt.server_label = None;
                rt.location = None;
                rt.connected_at = None;
                rt.connected_at_epoch = None;
                rt.kill_switch_active = unlocked;
            });
            let msg = match prev_label {
                Some(name) => format!("Disconnected from {name}"),
                None => "Disconnected".into(),
            };
            record_event(&app, "disconnect", msg);
            let snapshot = state.snapshot();
            emit(&app, &snapshot);
            spawn_ip_lookup(app.clone(), generation, 0);
            snapshot
        }
        Err(err) => fail(&app, err),
    }
}

async fn quick_connect_inner(app: AppHandle) -> TunnelSnapshot {
    if let Ok(servers) = airvpn::fetch_servers().await {
        app.state::<ClientState>().set_cached_servers(servers.clone());
        let best = servers
            .iter()
            .filter(|s| s.health.eq_ignore_ascii_case("ok"))
            .min_by_key(|s| s.currentload);

        if let Some(server) = best {
            let endpoint = format!("{}:{}", server.ip_v4_in3, config::wg_port(&app));
            let label = server.public_name.clone();
            let region = format!("{} · {}", server.country_name, server.location);
            return connect_inner(app, endpoint, label, region).await;
        }
    }

    let preset = config::presets(&app)
        .into_iter()
        .next()
        .or_else(|| model::presets().into_iter().next())
        .unwrap_or(Preset {
            id: "ch".into(),
            label: "Switzerland".into(),
            region: "Zurich".into(),
            endpoint: "ch3.vpn.airdns.org:1637".into(),
        });

    connect_inner(app, preset.endpoint, preset.label, preset.region).await
}

pub(crate) async fn connect_last_target(app: AppHandle) {
    let remembered = app
        .state::<ClientState>()
        .last_target()
        .or_else(|| config::last_target(&app));

    let fallback = remembered.or_else(|| config::presets(&app).into_iter().next().map(Target::from));

    match fallback {
        Some(target) => {
            let _ = connect_inner(app, target.endpoint, target.label, target.region).await;
        }
        None => {
            let _ = quick_connect_inner(app).await;
        }
    }
}

#[tauri::command]
async fn fetch_servers(app: AppHandle) -> Result<Vec<Server>, String> {
    let servers = airvpn::fetch_servers().await?;
    app.state::<ClientState>().set_cached_servers(servers.clone());
    Ok(servers)
}

#[tauri::command]
fn get_settings(app: AppHandle) -> Settings {
    let profile = config::profile(&app);
    let routing = config::routing_config(&app);
    Settings {
        has_private_key: profile.as_ref().map(|p| p.has_private_key()).unwrap_or(false),
        has_preshared_key: profile.as_ref().map(|p| p.has_preshared_key()).unwrap_or(false),
        address: profile.as_ref().map(|p| p.address.clone()).unwrap_or_default(),
        profile_ready: profile.as_ref().map(|p| p.ready()).unwrap_or(false),
        tunnel_name: config::TUNNEL_NAME.into(),
        presets: config::presets(&app),
        zoom: config::zoom(&app),
        last_target: config::last_target(&app),
        start_minimized: config::start_minimized(&app),
        auto_connect: config::auto_connect(&app),
        autostart: autostart_enabled(&app),
        wg_port: config::wg_port(&app),
        auto_failover: config::auto_failover(&app),
        kill_switch: config::kill_switch(&app),
        allow_lan: routing.allow_lan,
        notify_on_failover: config::notify_on_failover(&app),
        excluded_cidrs: routing.excluded_cidrs,
        dns_override: routing.dns_override,
        mtu_override: routing.mtu_override,
    }
}

fn port_change_target(state: &ClientState, saved_port: u16) -> Option<(String, String, String)> {
    let active = {
        let rt = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if rt.state == "connected" {
            match (rt.endpoint.clone(), rt.server_label.clone(), rt.location.clone()) {
                (Some(endpoint), Some(label), Some(region)) => Some((endpoint, label, region)),
                _ => None,
            }
        } else {
            None
        }
    };
    let (endpoint, label, region) = active?;
    let next_endpoint = config::with_port(&endpoint, saved_port).ok()?;
    (next_endpoint != endpoint).then_some((next_endpoint, label, region))
}

#[tauri::command]
async fn set_wg_port(app: AppHandle, port: u16) -> Result<Settings, String> {
    let saved = config::save_wg_port(&app, port)?;
    let state = app.state::<ClientState>();
    let _transition = state.transition.lock().await;
    if let Some((next_endpoint, label, region)) = port_change_target(&state, saved) {
        let snapshot = connect_inner_locked(&app, next_endpoint, label, region).await;
        if snapshot.state == "error" {
            return Err(snapshot
                .error
                .unwrap_or_else(|| "Could not reconnect on the new port.".into()));
        }
    }
    drop(_transition);
    Ok(get_settings(app))
}

#[tauri::command]
fn set_auto_failover(app: AppHandle, enabled: bool) -> Result<Settings, String> {
    config::save_auto_failover(&app, enabled)?;
    Ok(get_settings(app))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KillSwitchAction {
    Arm,
    Disarm,
    Noop,
}

fn kill_switch_plan(enabled: bool, is_connected: bool, ks_active: bool) -> KillSwitchAction {
    if enabled && is_connected {
        KillSwitchAction::Arm
    } else if !enabled && ks_active {
        KillSwitchAction::Disarm
    } else {
        KillSwitchAction::Noop
    }
}

#[tauri::command]
async fn set_kill_switch(app: AppHandle, enabled: bool) -> Result<Settings, String> {
    let state = app.state::<ClientState>();
    let _transition = state.transition.lock().await;
    config::save_kill_switch(&app, enabled)?;
    let allow_lan = config::allow_lan(&app);

    let (is_connected, endpoint, ks_active) = {
        let rt = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
        (
            rt.state == "connected",
            rt.endpoint.clone(),
            rt.kill_switch_active,
        )
    };

    match kill_switch_plan(enabled, is_connected, ks_active) {
        KillSwitchAction::Arm => {
            let res = tauri::async_runtime::spawn_blocking(move || {
                set_kill_switch_via(true, endpoint, allow_lan, true)
            })
            .await
            .unwrap_or_else(|e| Err(format!("Kill switch worker failed: {e}")));
            if let Err(err) = res {
                let _ = config::save_kill_switch(&app, false);
                return Err(err);
            }
            state.update(|rt| rt.kill_switch_active = true);
            emit(&app, &state.snapshot());
        }
        KillSwitchAction::Disarm => {
            let res = tauri::async_runtime::spawn_blocking(|| {
                set_kill_switch_via(false, None, false, false)
            })
            .await
            .unwrap_or_else(|e| Err(format!("Kill switch worker failed: {e}")));
            if let Err(err) = res {
                let _ = config::save_kill_switch(&app, true);
                return Err(err);
            }
            state.update(|rt| rt.kill_switch_active = false);
            emit(&app, &state.snapshot());
        }
        KillSwitchAction::Noop => {}
    }

    drop(_transition);
    Ok(get_settings(app))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RoutingChangeAction {
    Reconnect {
        endpoint: String,
        label: String,
        region: String,
    },
    UpdateKillSwitch {
        endpoint: Option<String>,
        allow_lan: bool,
    },
    Noop,
}

fn routing_change_plan(
    previous: &config::RoutingConfig,
    saved: &config::RoutingConfig,
    state: &ClientState,
) -> RoutingChangeAction {
    if saved == previous {
        return RoutingChangeAction::Noop;
    }
    let rt = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
    if rt.state == "connected" {
        if let (Some(endpoint), Some(label)) = (rt.endpoint.clone(), rt.server_label.clone()) {
            return RoutingChangeAction::Reconnect {
                endpoint,
                label,
                region: rt.location.clone().unwrap_or_default(),
            };
        }
    }
    if rt.kill_switch_active && saved.allow_lan != previous.allow_lan {
        return RoutingChangeAction::UpdateKillSwitch {
            endpoint: rt.endpoint.clone(),
            allow_lan: saved.allow_lan,
        };
    }
    RoutingChangeAction::Noop
}

#[tauri::command]
async fn set_routing_config(
    app: AppHandle,
    allow_lan: bool,
    excluded_cidrs: Vec<String>,
    dns_override: Option<String>,
    mtu_override: Option<u32>,
) -> Result<Settings, String> {
    let state = app.state::<ClientState>();
    let _transition = state.transition.lock().await;
    let previous = config::routing_config(&app);
    let saved = config::save_routing_config(
        &app,
        config::RoutingConfig {
            allow_lan,
            excluded_cidrs,
            dns_override,
            mtu_override,
        },
    )?;
    match routing_change_plan(&previous, &saved, &state) {
        RoutingChangeAction::Reconnect {
            endpoint,
            label,
            region,
        } => {
            let snapshot = connect_inner_locked(&app, endpoint, label, region).await;
            if snapshot.state == "error" {
                return Err(snapshot
                    .error
                    .unwrap_or_else(|| "Could not reconnect with updated routing.".into()));
            }
        }
        RoutingChangeAction::UpdateKillSwitch {
            endpoint,
            allow_lan: next_lan,
        } => {
            let res = tauri::async_runtime::spawn_blocking(move || {
                set_kill_switch_via(true, endpoint, next_lan, false)
            })
            .await
            .unwrap_or_else(|e| Err(format!("Kill switch worker failed: {e}")));
            if let Err(err) = res {
                let _ = config::save_routing_config(&app, previous);
                return Err(err);
            }
        }
        RoutingChangeAction::Noop => {}
    }
    drop(_transition);
    Ok(get_settings(app))
}

#[tauri::command]
async fn unlock_network(app: AppHandle) -> Result<TunnelSnapshot, String> {
    let state = app.state::<ClientState>();
    let _transition = state.transition.lock().await;
    let generation = state.next_generation();

    let res =
        tauri::async_runtime::spawn_blocking(|| set_kill_switch_via(false, None, false, false))
            .await
            .unwrap_or_else(|e| Err(format!("Kill switch worker failed: {e}")));
    res?;

    state.update(|rt| {
        rt.kill_switch_active = false;
    });
    let snapshot = state.snapshot();
    emit(&app, &snapshot);
    spawn_ip_lookup(app.clone(), generation, 0);
    Ok(snapshot)
}

#[tauri::command]
fn set_notify_on_failover(app: AppHandle, enabled: bool) -> Result<Settings, String> {
    config::save_notify_on_failover(&app, enabled)?;
    Ok(get_settings(app))
}

#[tauri::command]
fn get_events(app: AppHandle) -> Vec<TunnelEvent> {
    app.state::<ClientState>().events()
}

#[tauri::command]
fn import_wg_conf(app: AppHandle, path: String) -> Result<Settings, String> {
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("Could not read {path}: {e}"))?;
    let profile = config::parse_conf(&text)?;
    config::save_profile(&app, profile)?;
    Ok(get_settings(app))
}

#[tauri::command]
async fn import_from_api_key(
    app: AppHandle,
    api_key: String,
    device: Option<String>,
) -> Result<Settings, String> {
    let profile = airvpn::fetch_wg_conf_by_api_key(&api_key, device.as_deref()).await?;
    config::save_profile(&app, profile)?;
    Ok(get_settings(app))
}

fn apply_wg_credentials(
    existing: Option<model::WgProfile>,
    private_key: Option<String>,
    preshared_key: Option<String>,
    address: String,
) -> Result<model::WgProfile, String> {
    let address = address.trim().to_string();
    if address.is_empty() || !address.contains('/') {
        return Err("The assigned address must include a prefix length, e.g. 10.0.0.2/32".into());
    }

    let mut profile = existing.unwrap_or_default();
    if let Some(key) = private_key
        .map(|value| value.trim().to_string())
        .filter(|k| !k.is_empty())
    {
        profile.private_key = key;
    }
    if let Some(raw) = preshared_key {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            profile.preshared_key = None;
        } else {
            profile.preshared_key = Some(trimmed.to_string());
        }
    }
    profile.address = address;

    if !profile.has_private_key() {
        return Err("A PrivateKey is required before Scirocco can connect.".into());
    }

    Ok(profile)
}

#[tauri::command]
fn save_wg_credentials(
    app: AppHandle,
    private_key: Option<String>,
    preshared_key: Option<String>,
    address: String,
) -> Result<Settings, String> {
    let profile = apply_wg_credentials(config::profile(&app), private_key, preshared_key, address)?;
    config::save_profile(&app, profile)?;
    Ok(get_settings(app))
}

#[tauri::command]
fn add_preset(app: AppHandle, preset: Preset) -> Result<Settings, String> {
    let mut list = config::presets(&app);
    if let Some(pin) = config::sanitize_presets(vec![preset])?.into_iter().next() {
        let exists = list
            .iter()
            .any(|p| p.endpoint.eq_ignore_ascii_case(&pin.endpoint));
        if !exists {
            list.push(pin);
            config::save_presets(&app, list)?;
            refresh_tray(&app);
        }
    }
    Ok(get_settings(app))
}

#[tauri::command]
fn remove_preset(app: AppHandle, id: String) -> Result<Settings, String> {
    let mut list = config::presets(&app);
    let before = list.len();
    list.retain(|preset| preset.id != id);
    if list.len() != before {
        config::save_presets(&app, list)?;
        refresh_tray(&app);
    }
    Ok(get_settings(app))
}

#[tauri::command]
fn get_env(app: AppHandle) -> EnvInfo {
    let tools = tools(&app);
    EnvInfo {
        wireguard_exe: tools.wireguard.map(|path| path.display().to_string()),
        wg_exe: tools.wg.map(|path| path.display().to_string()),
        elevated: wireguard::is_elevated(),
        service_running: service::ping(),
        default_template: config::default_template().display().to_string(),
    }
}

fn autostart_enabled(app: &AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("Could not add the login entry: {e}"))?;
    } else {
        manager
            .disable()
            .map_err(|e| format!("Could not remove the login entry: {e}"))?;
    }
    Ok(manager.is_enabled().unwrap_or(enabled))
}

#[tauri::command]
fn set_launch_prefs(
    app: AppHandle,
    start_minimized: bool,
    auto_connect: bool,
) -> Result<Settings, String> {
    config::save_launch_prefs(&app, start_minimized, auto_connect)?;
    Ok(get_settings(app))
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct UpdateInfo {
    pub available: bool,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub error: Option<String>,
}

#[tauri::command]
async fn check_updates(app: AppHandle) -> UpdateInfo {
    use tauri_plugin_updater::UpdaterExt;

    let updater = match app.updater() {
        Ok(updater) => updater,
        Err(err) => {
            return UpdateInfo {
                error: Some(err.to_string()),
                ..Default::default()
            }
        }
    };

    match updater.check().await {
        Ok(Some(update)) => UpdateInfo {
            available: true,
            version: Some(update.version.clone()),
            notes: update.body.clone(),
            error: None,
        },
        Ok(None) => UpdateInfo::default(),
        Err(err) => UpdateInfo {
            error: Some(err.to_string()),
            ..Default::default()
        },
    }
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = app
        .updater()
        .map_err(|e| format!("Updater unavailable: {e}"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Could not check for updates: {e}"))?
    else {
        return Err("Scirocco is already up to date.".into());
    };

    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Update install failed: {e}"))?;

    app.restart();
}

#[tauri::command]
async fn measure_latency(endpoints: Vec<String>) -> std::collections::HashMap<String, u32> {
    tauri::async_runtime::spawn_blocking(move || latency::measure(&endpoints))
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn set_zoom(app: AppHandle, window: tauri::WebviewWindow, factor: f64) -> Result<f64, String> {
    let clamped = config::clamp_zoom(factor);
    window
        .set_zoom(clamped)
        .map_err(|e| format!("Could not change the zoom level: {e}"))?;
    config::save_zoom(&app, clamped)
}

fn service_action_flag(action: &str) -> Result<(&'static str, bool), String> {
    match action {
        "install" => Ok(("--install", true)),
        "uninstall" => Ok(("--uninstall", false)),
        "start" => Ok(("--start", true)),
        "stop" => Ok(("--stop", false)),
        "restart" => Ok(("--restart", true)),
        other => Err(format!("unknown service action: {other}")),
    }
}

#[tauri::command]
async fn control_service(app: AppHandle, action: String) -> Result<EnvInfo, String> {
    let (flag, expect_running) = service_action_flag(&action)?;

    let dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
        .ok_or_else(|| "Could not locate the application directory.".to_string())?;

    service::elevate(&dir, flag)?;

    for _ in 0..40 {
        if service::ping() == expect_running {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    Ok(get_env(app))
}

fn resolve_endpoint_meta(
    endpoint: &str,
    servers: &[Server],
    presets: &[Preset],
    last_target: Option<&Target>,
) -> Option<(String, Option<String>)> {
    if let Some(host) = watchdog::host_of(endpoint) {
        if let Some(server) = servers
            .iter()
            .find(|s| s.ip_v4_in3.eq_ignore_ascii_case(&host))
        {
            let region = format!("{} · {}", server.country_name, server.location);
            return Some((server.public_name.clone(), Some(region)));
        }
    }
    if let Some(preset) = presets
        .iter()
        .find(|p| p.endpoint.eq_ignore_ascii_case(endpoint))
    {
        let region = (!preset.region.is_empty()).then(|| preset.region.clone());
        return Some((preset.label.clone(), region));
    }
    if let Some(target) = last_target.filter(|t| t.endpoint.eq_ignore_ascii_case(endpoint)) {
        let region = (!target.region.is_empty()).then(|| target.region.clone());
        return Some((target.label.clone(), region));
    }
    None
}

fn is_ip_endpoint(endpoint: &str) -> bool {
    watchdog::host_of(endpoint)
        .map(|host| {
            let bare = host.trim_start_matches('[').trim_end_matches(']');
            bare.parse::<std::net::IpAddr>().is_ok()
        })
        .unwrap_or(false)
}

fn reconcile_live_stats(
    state: &ClientState,
    gen_before: u64,
    stats: &PeerStats,
    servers: &[Server],
    presets: &[Preset],
    last_target: Option<&Target>,
) -> Option<u64> {
    let mut transitioned = None;
    state.update(|rt| {
        if rt.generation != gen_before {
            return;
        }
        let idle =
            rt.state.is_empty() || matches!(rt.state.as_str(), "disconnected" | "error");
        let endpoint_changed = match (rt.endpoint.as_deref(), stats.endpoint.as_deref()) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(current), Some(live)) => !current.eq_ignore_ascii_case(live),
        };

        if idle || (rt.state == "connected" && endpoint_changed) {
            let prev_was_hostname = rt
                .endpoint
                .as_deref()
                .map(|ep| !is_ip_endpoint(ep))
                .unwrap_or(false);

            rt.generation = rt.generation.wrapping_add(1);
            rt.state = "connected".into();
            rt.error = None;
            rt.connected_at = Some(Instant::now());
            rt.connected_at_epoch = Some(now_secs());
            if let Some(live) = stats.endpoint.as_deref() {
                rt.endpoint = Some(live.to_string());
                if let Some((label, location)) =
                    resolve_endpoint_meta(live, servers, presets, last_target)
                {
                    rt.server_label = Some(label);
                    rt.location = location;
                } else if idle || !prev_was_hostname {
                    rt.server_label = Some(live.to_string());
                    rt.location = None;
                }
            }
            if !idle && endpoint_changed {
                rt.public_ip = None;
            }
            transitioned = Some(rt.generation);
        }
    });
    transitioned
}

fn reconcile_tunnel_drop(
    state: &ClientState,
    gen_before: u64,
    ks_active: bool,
) -> Option<(u64, Option<String>)> {
    let mut dropped = None;
    state.update(|rt| {
        rt.kill_switch_active = ks_active;
        if rt.generation == gen_before && rt.state == "connected" {
            rt.generation = rt.generation.wrapping_add(1);
            rt.state = "disconnected".into();
            rt.public_ip = None;
            rt.connected_at = None;
            rt.connected_at_epoch = None;
            dropped = Some((rt.generation, rt.server_label.clone()));
        }
    });
    dropped
}

#[tauri::command]
async fn get_snapshot(app: AppHandle) -> TunnelSnapshot {
    let state = app.state::<ClientState>();
    let gen_before = state.generation();

    let worker = app.clone();
    let (probe, ks_active) = tauri::async_runtime::spawn_blocking(move || {
        (
            tunnel_stats(&tools(&worker), config::TUNNEL_NAME),
            kill_switch_active_via(),
        )
    })
    .await
    .unwrap_or_else(|_| (Err("probe failed".into()), false));

    match probe {
        Ok(stats) => {
            let needs_reconcile = {
                let mut rt = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
                rt.kill_switch_active = ks_active;
                if rt.generation != gen_before {
                    false
                } else {
                    let idle = rt.state.is_empty()
                        || matches!(rt.state.as_str(), "disconnected" | "error");
                    let endpoint_changed =
                        match (rt.endpoint.as_deref(), stats.endpoint.as_deref()) {
                            (_, None) => false,
                            (None, Some(_)) => true,
                            (Some(current), Some(live)) => !current.eq_ignore_ascii_case(live),
                        };
                    idle || (rt.state == "connected" && endpoint_changed)
                }
            };
            let transitioned = if needs_reconcile {
                let (servers, _) = state.cached_servers();
                let presets = config::presets(&app);
                let last_target = config::last_target(&app);
                reconcile_live_stats(
                    &state,
                    gen_before,
                    &stats,
                    &servers,
                    &presets,
                    last_target.as_ref(),
                )
            } else {
                None
            };
            let mut snapshot = state.snapshot();
            if let Some(generation) = transitioned {
                refresh_tray(&app);
                spawn_ip_lookup(app.clone(), generation, 0);
            }
            if snapshot.endpoint.is_none() {
                snapshot.endpoint = stats.endpoint.clone();
            }
            snapshot.handshake_age_secs = wireguard::handshake_age(&stats);
            snapshot.rx_bytes = Some(stats.rx_bytes);
            snapshot.tx_bytes = Some(stats.tx_bytes);
            snapshot
        }
        Err(_) => {
            let dropped = reconcile_tunnel_drop(&state, gen_before, ks_active);
            let snapshot = state.snapshot();
            if let Some((generation, dropped_label)) = dropped {
                let msg = match dropped_label {
                    Some(name) => format!("Tunnel dropped unexpectedly (was {name})"),
                    None => "Tunnel dropped unexpectedly".into(),
                };
                record_event(&app, "drop", msg.clone());
                notify::send(&app, "Scirocco tunnel dropped", msg);
                refresh_tray(&app);
                if !ks_active {
                    spawn_ip_lookup(app.clone(), generation, 0);
                }
            }
            snapshot
        }
    }
}

#[tauri::command]
async fn connect(app: AppHandle, endpoint: String, label: String, region: String) -> TunnelSnapshot {
    connect_inner(app, endpoint, label, region).await
}

#[tauri::command]
async fn disconnect(app: AppHandle) -> TunnelSnapshot {
    disconnect_inner(app).await
}

pub(crate) async fn quit_inner(app: AppHandle) {
    let state = app.state::<ClientState>().snapshot().state;
    let worker = app.clone();
    let active = matches!(state.as_str(), "connected" | "connecting")
        || tauri::async_runtime::spawn_blocking(move || {
            tunnel_stats(&tools(&worker), config::TUNNEL_NAME).is_ok()
        })
        .await
        .unwrap_or(false);

    if active {
        let _ = disconnect_inner(app.clone()).await;
    } else {
        let _ =
            tauri::async_runtime::spawn_blocking(|| set_kill_switch_via(false, None, false, false))
                .await;
    }
    app.exit(0);
}

#[tauri::command]
async fn quit_app(app: AppHandle) {
    quit_inner(app).await;
}

pub fn run() {
    airvpn::ensure_tls_provider();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(ClientState::default())
        .invoke_handler(tauri::generate_handler![
            fetch_servers,
            get_settings,
            import_wg_conf,
            import_from_api_key,
            save_wg_credentials,
            add_preset,
            remove_preset,
            get_env,
            set_zoom,
            set_autostart,
            set_launch_prefs,
            set_wg_port,
            set_auto_failover,
            set_kill_switch,
            set_routing_config,
            unlock_network,
            set_notify_on_failover,
            get_events,
            control_service,
            check_updates,
            install_update,
            measure_latency,
            get_snapshot,
            connect,
            disconnect,
            quit_app
        ])
        .setup(|app| {
            tray::init(app.handle())?;
            refresh_tray(app.handle());
            spawn_ip_lookup(app.handle().clone(), app.state::<ClientState>().generation(), 0);

            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_zoom(config::zoom(app.handle()));
                if config::start_minimized(app.handle()) {
                    let _ = window.hide();
                }
            }

            if config::auto_connect(app.handle()) {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let target = config::last_target(&handle).or_else(|| {
                        config::presets(&handle)
                            .into_iter()
                            .next()
                            .map(Target::from)
                    });
                    if let Some(target) = target {
                        let _ = connect_inner(handle, target.endpoint, target.label, target.region)
                            .await;
                    }
                });
            }

            watchdog::spawn(app.handle().clone());

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Scirocco");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_transition_bumps_the_generation() {
        let state = ClientState::default();
        let first = state.next_generation();
        let second = state.next_generation();
        assert_eq!(first, 1);
        assert_eq!(second, 2);
        assert!(second > first);
    }

    #[test]
    fn a_stale_generation_cannot_claim_the_connection() {
        let state = ClientState::default();
        let stale = state.next_generation();
        let current = state.next_generation();
        state.update(|rt| {
            rt.state = "connected".into();
        });

        let mut stale_applied = false;
        state.update(|rt| {
            if rt.generation == stale && rt.state == "connected" {
                rt.public_ip = Some("10.0.0.1".into());
                stale_applied = true;
            }
        });
        assert!(!stale_applied);
        assert!(state.snapshot().public_ip.is_none());

        state.update(|rt| {
            if rt.generation == current && rt.state == "connected" {
                rt.public_ip = Some("10.0.0.2".into());
            }
        });
        assert_eq!(state.snapshot().public_ip.as_deref(), Some("10.0.0.2"));
    }

    #[test]
    fn template_tracking_is_exact() {
        let state = ClientState::default();
        assert!(!state.template_matches("C:\\a.conf#1"));
        state.update(|rt| rt.template = Some("C:\\a.conf#1".into()));
        assert!(state.template_matches("C:\\a.conf#1"));
        assert!(!state.template_matches("C:\\a.conf#2"));
    }

    #[test]
    fn a_fresh_state_reports_disconnected() {
        let state = ClientState::default();
        assert_eq!(state.snapshot().state, "disconnected");
        assert!(state.last_target().is_none());
    }

    #[test]
    fn disconnect_failures_land_in_the_error_state() {
        let state = ClientState::default();
        state.update(|rt| {
            rt.state = "connected".into();
            rt.public_ip = Some("10.0.0.1".into());
        });

        let (failed, event) = fail_state(&state, "wg-quick down failed".into());
        assert_eq!(failed.state, "error");
        assert_eq!(failed.error.as_deref(), Some("wg-quick down failed"));
        assert!(failed.public_ip.is_none());
        assert_eq!(state.snapshot().state, "error");
        assert_eq!(event.kind, "error");
        assert_eq!(event.message, "wg-quick down failed");
        assert_eq!(state.events(), vec![event]);
    }

    #[test]
    fn event_ring_buffer_bounds_to_max_events() {
        let state = ClientState::default();
        for idx in 0..(MAX_EVENTS + 25) {
            state.push_event("connect", format!("event-{idx}"));
        }
        let events = state.events();
        assert_eq!(events.len(), MAX_EVENTS);
        assert_eq!(events.first().map(|e| e.message.as_str()), Some("event-25"));
        let expected_last = format!("event-{}", MAX_EVENTS + 24);
        assert_eq!(
            events.last().map(|e| e.message.as_str()),
            Some(expected_last.as_str())
        );
    }

    #[test]
    fn reconcile_live_stats_adopts_external_connect_and_swap() {
        let state = ClientState::default();
        let servers = vec![
            Server {
                public_name: "Ain".into(),
                country_name: "Switzerland".into(),
                country_code: "ch".into(),
                location: "Zurich".into(),
                ip_v4_in3: "185.156.175.66".into(),
                health: "ok".into(),
                ..Default::default()
            },
            Server {
                public_name: "Albali".into(),
                country_name: "United States".into(),
                country_code: "us".into(),
                location: "Los Angeles".into(),
                ip_v4_in3: "198.54.129.54".into(),
                health: "ok".into(),
                ..Default::default()
            },
        ];

        let first = PeerStats {
            endpoint: Some("185.156.175.66:1637".into()),
            handshake_epoch: Some(1_700_000_000),
            rx_bytes: 100,
            tx_bytes: 200,
        };
        let gen1 = reconcile_live_stats(&state, 0, &first, &servers, &[], None)
            .expect("should adopt external connect");
        assert_eq!(gen1, 1);
        let snap1 = state.snapshot();
        assert_eq!(snap1.state, "connected");
        assert_eq!(snap1.endpoint.as_deref(), Some("185.156.175.66:1637"));
        assert_eq!(snap1.server_label.as_deref(), Some("Ain"));
        assert_eq!(snap1.location.as_deref(), Some("Switzerland · Zurich"));

        // Unchanged endpoint is a no-op
        assert!(reconcile_live_stats(&state, gen1, &first, &servers, &[], None).is_none());

        // External swap updates endpoint, metadata, and clears stale public IP
        state.update(|rt| rt.public_ip = Some("185.156.175.66".into()));
        let swapped = PeerStats {
            endpoint: Some("198.54.129.54:47107".into()),
            handshake_epoch: Some(1_700_000_050),
            rx_bytes: 300,
            tx_bytes: 400,
        };
        let gen2 = reconcile_live_stats(&state, gen1, &swapped, &servers, &[], None)
            .expect("should reconcile external swap");
        assert_eq!(gen2, 2);
        let snap2 = state.snapshot();
        assert_eq!(snap2.endpoint.as_deref(), Some("198.54.129.54:47107"));
        assert_eq!(snap2.server_label.as_deref(), Some("Albali"));
        assert_eq!(snap2.location.as_deref(), Some("United States · Los Angeles"));
        assert!(snap2.public_ip.is_none());
    }

    #[test]
    fn resolve_endpoint_meta_checks_servers_presets_then_last_target() {
        let servers = vec![Server {
            public_name: "Ain".into(),
            country_name: "Switzerland".into(),
            country_code: "ch".into(),
            location: "Zurich".into(),
            ip_v4_in3: "185.156.175.66".into(),
            health: "ok".into(),
            ..Default::default()
        }];
        let presets = vec![
            Preset {
                id: "ch".into(),
                label: "Switzerland".into(),
                region: "Zurich".into(),
                endpoint: "ch3.vpn.airdns.org:1637".into(),
            },
            Preset {
                id: "bare".into(),
                label: "Bare Preset".into(),
                region: String::new(),
                endpoint: "nl3.vpn.airdns.org:51820".into(),
            },
        ];
        let last = Target {
            endpoint: "10.20.30.40:47107".into(),
            label: "Custom Node".into(),
            region: "Home".into(),
        };

        assert_eq!(
            resolve_endpoint_meta("185.156.175.66:51820", &servers, &presets, Some(&last)),
            Some(("Ain".into(), Some("Switzerland · Zurich".into())))
        );
        assert_eq!(
            resolve_endpoint_meta("CH3.VPN.AIRDNS.ORG:1637", &servers, &presets, Some(&last)),
            Some(("Switzerland".into(), Some("Zurich".into())))
        );
        assert_eq!(
            resolve_endpoint_meta("nl3.vpn.airdns.org:51820", &servers, &presets, Some(&last)),
            Some(("Bare Preset".into(), None))
        );
        assert_eq!(
            resolve_endpoint_meta("10.20.30.40:47107", &servers, &presets, Some(&last)),
            Some(("Custom Node".into(), Some("Home".into())))
        );
        assert_eq!(
            resolve_endpoint_meta("9.9.9.9:1637", &servers, &presets, Some(&last)),
            None
        );
    }

    #[test]
    fn is_ip_endpoint_distinguishes_literals_from_hostnames() {
        assert!(is_ip_endpoint("185.156.175.66:1637"));
        assert!(is_ip_endpoint("[2001:db8::1]:51820"));
        assert!(is_ip_endpoint("10.0.0.1"));
        assert!(!is_ip_endpoint("ch3.vpn.airdns.org:1637"));
        assert!(!is_ip_endpoint(""));
    }

    #[test]
    fn reconcile_live_stats_preserves_label_on_hostname_to_ip_resolution() {
        let state = ClientState::default();
        let gen0 = state.next_generation();
        state.update(|rt| {
            rt.state = "connected".into();
            rt.endpoint = Some("ch3.vpn.airdns.org:1637".into());
            rt.server_label = Some("Switzerland".into());
            rt.location = Some("Zurich".into());
            rt.public_ip = Some("1.2.3.4".into());
        });

        let resolved = PeerStats {
            endpoint: Some("198.51.100.77:1637".into()),
            handshake_epoch: Some(1_700_000_010),
            rx_bytes: 50,
            tx_bytes: 60,
        };
        let gen1 = reconcile_live_stats(&state, gen0, &resolved, &[], &[], None)
            .expect("should update resolved endpoint");
        assert_eq!(gen1, gen0 + 1);
        let snap = state.snapshot();
        assert_eq!(snap.endpoint.as_deref(), Some("198.51.100.77:1637"));
        assert_eq!(snap.server_label.as_deref(), Some("Switzerland"));
        assert_eq!(snap.location.as_deref(), Some("Zurich"));
        assert!(snap.public_ip.is_none());
    }

    #[test]
    fn reconcile_live_stats_ignores_stale_generation_and_in_flight_states() {
        let state = ClientState::default();
        let gen1 = state.next_generation();
        let stats = PeerStats {
            endpoint: Some("185.156.175.66:1637".into()),
            handshake_epoch: Some(1_700_000_000),
            rx_bytes: 10,
            tx_bytes: 20,
        };

        assert!(reconcile_live_stats(&state, 0, &stats, &[], &[], None).is_none());

        for inflight in ["connecting", "disconnecting"] {
            state.update(|rt| rt.state = inflight.into());
            assert!(reconcile_live_stats(&state, gen1, &stats, &[], &[], None).is_none());
            assert_eq!(state.snapshot().state, inflight);
        }
    }

    #[test]
    fn reconcile_live_stats_adopts_from_error_and_replaces_unknown_ip_swap() {
        let state = ClientState::default();
        state.update(|rt| {
            rt.state = "error".into();
            rt.error = Some("previous failure".into());
        });

        let first = PeerStats {
            endpoint: Some("198.51.100.10:1637".into()),
            handshake_epoch: None,
            rx_bytes: 0,
            tx_bytes: 0,
        };
        let gen1 = reconcile_live_stats(&state, 0, &first, &[], &[], None)
            .expect("should adopt from error state");
        let snap1 = state.snapshot();
        assert_eq!(snap1.state, "connected");
        assert!(snap1.error.is_none());
        assert_eq!(snap1.server_label.as_deref(), Some("198.51.100.10:1637"));

        let no_endpoint = PeerStats {
            endpoint: None,
            handshake_epoch: None,
            rx_bytes: 1,
            tx_bytes: 2,
        };
        assert!(reconcile_live_stats(&state, gen1, &no_endpoint, &[], &[], None).is_none());

        let second = PeerStats {
            endpoint: Some("198.51.100.20:51820".into()),
            handshake_epoch: None,
            rx_bytes: 3,
            tx_bytes: 4,
        };
        let gen2 = reconcile_live_stats(&state, gen1, &second, &[], &[], None)
            .expect("should update unknown IP swap");
        assert_eq!(gen2, gen1 + 1);
        let snap2 = state.snapshot();
        assert_eq!(snap2.server_label.as_deref(), Some("198.51.100.20:51820"));
        assert!(snap2.location.is_none());
    }

    #[test]
    fn reconcile_tunnel_drop_transitions_connected_only_for_matching_generation() {
        let state = ClientState::default();
        let gen1 = state.next_generation();
        state.update(|rt| {
            rt.state = "connected".into();
            rt.server_label = Some("Ain".into());
            rt.public_ip = Some("185.156.175.66".into());
            rt.connected_at = Some(Instant::now());
            rt.connected_at_epoch = Some(1_700_000_000);
        });

        // Stale generation still updates kill_switch_active but does not drop state
        assert!(reconcile_tunnel_drop(&state, 0, true).is_none());
        assert_eq!(state.snapshot().state, "connected");
        assert!(state.snapshot().kill_switch_active);

        let (gen2, label) =
            reconcile_tunnel_drop(&state, gen1, true).expect("matching gen should drop");
        assert_eq!(gen2, gen1 + 1);
        assert_eq!(label.as_deref(), Some("Ain"));
        let snap = state.snapshot();
        assert_eq!(snap.state, "disconnected");
        assert!(snap.public_ip.is_none());
        assert!(snap.kill_switch_active);

        // Already disconnected is a no-op
        assert!(reconcile_tunnel_drop(&state, gen2, false).is_none());
        assert!(!state.snapshot().kill_switch_active);
    }

    #[test]
    fn cached_servers_round_trips_and_records_timestamp() {
        let state = ClientState::default();
        let (initial, fetched) = state.cached_servers();
        assert!(initial.is_empty());
        assert!(fetched.is_none());

        state.set_cached_servers(vec![Server {
            public_name: "Ain".into(),
            ..Default::default()
        }]);
        let (cached, fetched_after) = state.cached_servers();
        assert_eq!(cached.len(), 1);
        assert_eq!(cached[0].public_name, "Ain");
        assert!(fetched_after.is_some());
    }

    #[test]
    fn port_change_target_only_triggers_when_connected_and_port_differs() {
        let state = ClientState::default();
        assert!(port_change_target(&state, 51820).is_none());

        state.update(|rt| {
            rt.state = "connected".into();
            rt.endpoint = Some("185.156.175.66:1637".into());
            rt.server_label = Some("Ain".into());
            rt.location = Some("Switzerland · Zurich".into());
        });

        assert!(port_change_target(&state, 1637).is_none());
        assert_eq!(
            port_change_target(&state, 51820),
            Some((
                "185.156.175.66:51820".into(),
                "Ain".into(),
                "Switzerland · Zurich".into()
            ))
        );

        // Missing location suppresses reconnect target
        state.update(|rt| rt.location = None);
        assert!(port_change_target(&state, 47107).is_none());
    }

    #[test]
    fn kill_switch_plan_covers_arm_disarm_and_noop_states() {
        assert_eq!(kill_switch_plan(true, true, false), KillSwitchAction::Arm);
        assert_eq!(kill_switch_plan(true, true, true), KillSwitchAction::Arm);
        assert_eq!(kill_switch_plan(true, false, false), KillSwitchAction::Noop);
        assert_eq!(kill_switch_plan(false, true, true), KillSwitchAction::Disarm);
        assert_eq!(
            kill_switch_plan(false, false, true),
            KillSwitchAction::Disarm
        );
        assert_eq!(
            kill_switch_plan(false, true, false),
            KillSwitchAction::Noop
        );
        assert_eq!(
            kill_switch_plan(false, false, false),
            KillSwitchAction::Noop
        );
    }

    #[test]
    fn routing_change_plan_handles_reconnect_ks_lan_update_and_noop() {
        let prev = config::RoutingConfig::default();
        let state = ClientState::default();

        // Unchanged config is always Noop
        assert_eq!(
            routing_change_plan(&prev, &prev, &state),
            RoutingChangeAction::Noop
        );

        let lan_changed = config::RoutingConfig {
            allow_lan: true,
            ..Default::default()
        };

        // Disconnected without active kill switch -> Noop
        assert_eq!(
            routing_change_plan(&prev, &lan_changed, &state),
            RoutingChangeAction::Noop
        );

        // Disconnected with active kill switch + allow_lan change -> UpdateKillSwitch
        state.update(|rt| {
            rt.kill_switch_active = true;
            rt.endpoint = Some("185.156.175.66:1637".into());
        });
        assert_eq!(
            routing_change_plan(&prev, &lan_changed, &state),
            RoutingChangeAction::UpdateKillSwitch {
                endpoint: Some("185.156.175.66:1637".into()),
                allow_lan: true,
            }
        );

        // Disconnected with active kill switch + non-LAN change -> Noop
        let mtu_changed = config::RoutingConfig {
            mtu_override: Some(1380),
            ..Default::default()
        };
        assert_eq!(
            routing_change_plan(&prev, &mtu_changed, &state),
            RoutingChangeAction::Noop
        );

        // Connected -> Reconnect
        state.update(|rt| {
            rt.state = "connected".into();
            rt.server_label = Some("Ain".into());
            rt.location = Some("Switzerland · Zurich".into());
        });
        assert_eq!(
            routing_change_plan(&prev, &mtu_changed, &state),
            RoutingChangeAction::Reconnect {
                endpoint: "185.156.175.66:1637".into(),
                label: "Ain".into(),
                region: "Switzerland · Zurich".into(),
            }
        );
    }

    #[test]
    fn apply_wg_credentials_validates_address_key_and_preshared_key_clearing() {
        assert!(apply_wg_credentials(None, Some("priv".into()), None, "10.0.0.2".into()).is_err());
        assert!(apply_wg_credentials(None, Some("priv".into()), None, "   ".into()).is_err());
        assert!(apply_wg_credentials(None, None, None, "10.0.0.2/32".into()).is_err());

        let created = apply_wg_credentials(
            None,
            Some("  priv-key  ".into()),
            Some("  psk-key  ".into()),
            " 10.0.0.2/32 ".into(),
        )
        .expect("valid profile");
        assert_eq!(created.private_key, "priv-key");
        assert_eq!(created.preshared_key.as_deref(), Some("psk-key"));
        assert_eq!(created.address, "10.0.0.2/32");

        // Omitting private_key and preshared_key preserves existing values
        let kept = apply_wg_credentials(Some(created.clone()), None, None, "10.0.0.3/32".into())
            .expect("preserve existing keys");
        assert_eq!(kept.private_key, "priv-key");
        assert_eq!(kept.preshared_key.as_deref(), Some("psk-key"));
        assert_eq!(kept.address, "10.0.0.3/32");

        // Passing blank preshared_key explicitly clears it
        let cleared = apply_wg_credentials(
            Some(created),
            Some("   ".into()),
            Some("   ".into()),
            "10.0.0.4/32".into(),
        )
        .expect("clear psk");
        assert_eq!(cleared.private_key, "priv-key");
        assert!(cleared.preshared_key.is_none());
    }

    #[test]
    fn service_action_flag_maps_valid_actions_and_rejects_unknown() {
        assert_eq!(service_action_flag("install"), Ok(("--install", true)));
        assert_eq!(service_action_flag("uninstall"), Ok(("--uninstall", false)));
        assert_eq!(service_action_flag("start"), Ok(("--start", true)));
        assert_eq!(service_action_flag("stop"), Ok(("--stop", false)));
        assert_eq!(service_action_flag("restart"), Ok(("--restart", true)));
        assert!(service_action_flag("reload").is_err());
        assert!(service_action_flag("").is_err());
    }
}
