# Scirocco

Desktop client for AirVPN's WireGuard endpoints (Windows and Linux). Tauri v2 (Rust) shell, Preact + Tailwind v4 frontend.

## What it does

- Pulls the live server list from `https://airvpn.org/api/status/` (country, city, load, health, entry IPv4) and probes server latency over ICMP.
- Talks to a small privileged helper service (`SciroccoService` over a Windows named pipe, or `scirocco.service` over a Linux Unix socket), so connecting and disconnecting never raises a UAC/polkit prompt.
- Includes a privileged kill switch (Windows Filtering Platform on Windows, `nftables` on Linux) with optional LAN bypass, plus split-tunnel CIDR exclusions and DNS/MTU overrides.
- Runs an auto-failover watchdog for missed/stale handshakes and overloaded servers, with a tunnel activity log and desktop failover notifications.
- Stores your WireGuard credentials (`WgProfile`: private key, optional preshared key, assigned address, optional DNS/MTU/keepalive/peer key) in `settings.json` inside the app config directory, either by importing an AirVPN `.conf` or pasting keys in Settings. Renders the active runtime config to the app local data directory before bringing up the tunnel.
- Swaps regions without dropping the adapter: when the tunnel is already up and the profile fingerprint has not changed, it moves the peer endpoint in place with `wg set` instead of tearing the tunnel down.
- Drives WireGuardNT on Windows (`wireguard.exe /installtunnelservice` and `/uninstalltunnelservice`) or `wg-quick` on Linux, reads handshake and traffic counters from `wg show <name> dump`, and looks up the public IP via `api.ipify.org` with fallbacks to `icanhazip.com` and `ifconfig.me/ip`.
- Includes a `scirocco` CLI sidecar (`scirocco status`, `scirocco connect`, `scirocco disconnect`, `scirocco servers`, `scirocco service ...`, `scirocco upgrade`) installed on PATH by the Windows NSIS installer.
- Tray menu: connection status, Quick Connect, pinned presets, Connect, Disconnect, Show / Hide, Quit.

## Requirements

- **Windows 10/11:** `wireguard.exe` and `wg.exe` ship in `src-tauri/resources/` and are resolved from there first, falling back to `Program Files\WireGuard`. One-time elevation registers `SciroccoService` (handled by the NSIS installer or Settings -> Background service).
- **Linux:** `wg` and `wg-quick` (`wireguard-tools`) on `PATH`, plus `systemd` and `pkexec` for the `scirocco.service` helper.
- An AirVPN account and a WireGuard config export (or your PrivateKey + assigned tunnel address). On first run, Scirocco checks `%USERPROFILE%\Downloads\AirVPN_All-servers_UDP-1637-Entry3.conf` to migrate legacy setups; otherwise import any `.conf` or paste keys in Settings.

## Elevation model

Installing a WireGuard tunnel is a system-level operation, so the GUI never does it itself:

```
Scirocco (unprivileged)  --JSON over \\.\pipe\scirocco-service (Win) / /run/scirocco/service.sock (Linux)-->  scirocco-service
                                                                                                               |-- wireguard.exe / wg-quick
                                                                                                               |-- wg show <tunnel> dump
                                                                                                               |-- wg set <tunnel> peer <key> endpoint
```

- On Windows, the pipe DACL grants `Authenticated Users` generic read/write. On Linux, `/run/scirocco/service.sock` is `0600`, chowned to the installing user (`PKEXEC_UID` / `SUDO_UID` saved in `/etc/scirocco/allowed-uid`), and checked with `SO_PEERCRED` on every connection. `wireguard::validate_conf_text` rejects `PreUp`/`PostUp`/`PreDown`/`PostDown`/`SaveConfig`, unknown keys/sections, and control characters before staging `/etc/wireguard/scirocco.conf` atomically at `0600`.
- Requests are one JSON object per line: `{"op":"ping"}`, `{"op":"install","conf":"..."}`, `{"op":"uninstall","name":"scirocco"}`, `{"op":"show","name":"scirocco"}`, `{"op":"set_endpoint","name":"scirocco","pubkey":"...","endpoint":"1.2.3.4:1637"}`, `{"op":"set_kill_switch","enabled":true,"allow_endpoint":"...","allow_lan":false}`, `{"op":"kill_switch_status"}`. Replies are `{"ok":true}` or `{"ok":false,"error":"..."}`, with `stats` on `show` and `kill_switch_active` on `kill_switch_status`.
- If the service isn't running and the app is already elevated, it shells out to WireGuard directly. Otherwise, the connect path returns an actionable error and Settings offers one-click service installation.
- `scirocco-service --console` (Windows) serves in the foreground, `--ping` checks whether the service answers, and `--install` / `--uninstall` / `--start` / `--stop` / `--restart` manage the service registration.

## Development

```
npm install
npm run build        # typecheck + bundle the frontend
npm run tauri dev    # frontend dev server + the desktop shell
cd src-tauri && cargo check
```

`npm run build` only produces `dist/`. To produce the executables and installer:

```
cd src-tauri && cargo build          # debug binaries under src-tauri/target/debug/
npm run tauri build                  # installer under src-tauri/target/release/bundle/
```

`tauri build` runs `npm run build:bundle`, which builds `scirocco-service` and `scirocco-cli` and stages them as sidecars Tauri bundles next to the app. On Windows, `src-tauri/installer.nsh` registers and starts `SciroccoService`, installs `scirocco.exe` (the CLI) to `%LOCALAPPDATA%\Scirocco\bin` on user `PATH`, and cleans both up on uninstall.

`src-tauri/binaries/scirocco-service-<triple>` and `scirocco-cli-<triple>` are generated: `build.rs` writes placeholders so plain `cargo build` and `cargo test` work before the staging script overwrites them with real binaries for release builds.

## Updating

```
npm run upgrade
```

Builds the NSIS bundle, runs the setup with `/S`, and relaunches the app - no wizard, no UAC ceremony beyond the installer's own prompt. You can also run `scirocco upgrade [path-to-setup.exe]` from the CLI.

## Layout

```
src/                       Preact UI
  app.tsx                  state, polling, shortcuts, tray event wiring
  components/              Rail, Sidebar, StatusPanel, TemplatePicker, ThroughputChart, CountryFlag, LoadBar, Brand
  lib/                     invoke wrappers, lookup helpers, SVG flags, shared types
src-tauri/src/
  lib.rs                   Tauri commands, connection state machine, tray dispatch
  model.rs                 shared data models and AirVPN defaults
  airvpn.rs                AirVPN status API and public IP lookup with fallbacks
  latency.rs               ICMP latency probing
  config.rs                WgProfile parsing/validation/rendering, fingerprinting, atomic settings persistence
  wireguard.rs             tool resolution, WireGuard process control, dump parsing
  service.rs               JSON line protocol, Windows named pipe / SCM and Linux Unix socket / systemd
  killswitch.rs            WFP (Windows) and nftables (Linux) kill switch rules
  watchdog.rs              auto-failover watchdog for missed/stale handshakes and high load
  notify.rs                desktop failover notifications
  tray.rs                  tray icon and menu
  bin/scirocco-service.rs  privileged helper service entry point
  bin/scirocco-cli.rs      CLI sidecar (status, connect, disconnect, servers, service, upgrade)
```

## Notes

- Default AirVPN presets use UDP port `1637`; the status panel displays the actual port of the active endpoint.
- Your `WgProfile` (including `private_key` and optional `preshared_key`) is stored in `settings.json` in the OS app config directory (`0600` on Unix) and rendered into the runtime `scirocco.conf` when connecting. Raw keys are never sent back to the UI or logged.
- The tunnel name is fixed as `scirocco`, so a cold connect replaces the previous tunnel; a warm swap moves the peer endpoint in place.
