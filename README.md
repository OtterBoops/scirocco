# Scirocco

Fast, self-contained WireGuard desktop client and CLI for [AirVPN](https://airvpn.org) on Windows and Linux. Built with Tauri v2 (Rust), Preact, and Tailwind CSS v4.

## Features

- **Live AirVPN server browser** - Pulls live server load, health, city, and entry IPv4 from AirVPN's status API with ICMP latency probing and pinned presets.
- **Zero-prompt connects** - A small privileged background service (`SciroccoService` on Windows, `scirocco.service` on Linux) handles WireGuard and firewall operations so connects, disconnects, and server swaps never trigger UAC or polkit prompts.
- **Warm region swaps** - When switching servers with the same profile and routing fingerprint, Scirocco updates the peer endpoint in place via `wg set` instead of tearing down and rebuilding the adapter.
- **Kill switch and routing controls** - Privileged kill switch using Windows Filtering Platform (WFP) on Windows and `nftables` on Linux, with optional LAN bypass, split-tunnel CIDR exclusions, and DNS/MTU overrides.
- **Selectable WireGuard ports** - Switch between AirVPN WireGuard UDP ports `1637`, `51820`, and `47107`.
- **Auto-failover watchdog** - Detects missed handshakes, stale handshakes, and overloaded servers, automatically fails over to a healthier peer in the same country, logs tunnel activity, and sends desktop notifications.
- **Ops CLI (`scirocco`)** - Scriptable CLI sidecar for connecting, disconnecting, listing servers, checking status (`--json`), managing the background service, and upgrading.
- **System tray** - Connection status, Quick Connect, pinned presets, Connect/Disconnect, Show/Hide, and Quit.

## Install

Download the latest release bundle from [GitHub Releases](https://github.com/OtterBoops/scirocco/releases):

- **Windows 10/11:** Run the NSIS installer (`Scirocco_*-setup.exe`). It bundles `wireguard.exe` and `wg.exe`, registers and starts `SciroccoService`, and installs `scirocco.exe` on your user `PATH` (`%LOCALAPPDATA%\Scirocco\bin`).
- **Linux (x86_64):** Install the `.deb` package or run the `.AppImage`. Make sure `wireguard-tools` (`wg`, `wg-quick`) and `nftables` (`nft`, for the kill switch) are installed, along with `systemd` and `pkexec` for the `scirocco.service` helper.

### First-run setup

You need an AirVPN account and a WireGuard configuration export (or your `PrivateKey` and assigned tunnel address):

1. Open **Settings** and import an AirVPN `.conf` file, fetch your keys once with an AirVPN API key (`airvpn.org/apisettings`), or paste your WireGuard keys directly.
2. On first run, Scirocco also checks `%USERPROFILE%\Downloads\AirVPN_All-servers_UDP-1637-Entry3.conf` (Windows) or `$HOME/Downloads/AirVPN_All-servers_UDP-1637-Entry3.conf` (Linux) to migrate legacy setups.
3. Credentials are stored in `settings.json` inside the OS app config directory (`0600` on Unix) and rendered into the runtime `scirocco.conf` when connecting. Raw keys are never sent back to the UI or logged.

## CLI

```sh
scirocco status [--json]
scirocco connect <preset|country|host:port|--fastest>
scirocco disconnect
scirocco servers [--country <code>] [--json]
scirocco service install|uninstall|start|stop|restart|status
scirocco update [--check] [--force] [path-to-setup.exe]
```

Examples:

```sh
scirocco connect --fastest
scirocco connect ch
scirocco servers --country de --json
scirocco status --json
scirocco disconnect
```

`connect` and `disconnect` follow the saved kill switch and LAN bypass settings (arming/updating on connect and clearing on disconnect or rollback). `update` downloads the matching GitHub release and its `.sig` file and verifies the minisign signature against the embedded updater public key; on Windows it then runs the installer silently and relaunches the GUI if it was running, while on Linux it saves the file under `$XDG_DATA_HOME/space.ottr.scirocco/updates/` (default `~/.local/share/space.ottr.scirocco/updates/`), marks `.AppImage` downloads executable (`0755`), and prints the path for manual installation.

## Architecture and elevation model

Installing a WireGuard tunnel and managing firewall rules require elevated privileges, so the unprivileged GUI and CLI talk to `scirocco-service` over local IPC:

```text
Scirocco GUI / CLI (unprivileged)
  --JSON lines over \\.\pipe\scirocco-service (Windows) or /run/scirocco/service.sock (Linux)-->
    scirocco-service (elevated)
      |-- wireguard.exe (WireGuardNT) / wg-quick
      |-- wg show <tunnel> dump & wg set <tunnel> peer <key> endpoint
      |-- Windows Filtering Platform (WFP) / nftables kill switch
```

- **Windows:** The named pipe DACL grants `Authenticated Users` generic read/write for zero-prompt interactive desktop use.
- **Linux:** `/run/scirocco/service.sock` is `0600`, owned by the installing user (`PKEXEC_UID` / `SUDO_UID` recorded in `/etc/scirocco/allowed-uid`), and enforced via `SO_PEERCRED` on every connection. Before staging `/etc/wireguard/scirocco.conf` atomically at `0600`, `wireguard::validate_conf_text` rejects `PreUp`/`PostUp`/`PreDown`/`PostDown`/`SaveConfig`, unknown keys/sections, and control characters.
- **Fallback:** If the service is not running and the app is already elevated, it drives WireGuard directly. Otherwise, Settings offers one-click service installation.
- **Protocol:** One JSON object per line (capped at 64 KiB: `ping`, `install`, `uninstall`, `show`, `set_endpoint`, `set_kill_switch`, `kill_switch_status`), replying with `{"ok":true}` or `{"ok":false,"error":"..."}` plus `stats` on `show` and `kill_switch_active` on `kill_switch_status`. `install` validates configs with `wireguard::validate_conf_text` on both platforms, and tunnel operations only accept the `scirocco` tunnel name.
- **Service flags:** `scirocco-service` supports `--install`, `--uninstall`, `--start`, `--stop`, `--restart`, `--ping`, `--unlock` (clears kill switch rules; routes over the named pipe on Windows when the service is running, falling back to direct cleanup when stopped), and `--console` (Windows foreground mode).

## Development

```sh
npm install
npm run build        # typecheck + bundle the frontend
npm test             # Node unit tests for frontend helpers
npm run tauri dev    # frontend dev server + desktop shell
cargo test --manifest-path src-tauri/Cargo.toml
```

Building installers and sidecars:

```sh
cd src-tauri && cargo build                    # debug binaries under src-tauri/target/debug/
npm run tauri build                            # NSIS (Windows, default target in tauri.conf.json)
npm run tauri build -- --bundles appimage,deb  # AppImage/deb (Linux) under src-tauri/target/release/bundle/
```

`tauri build` runs `npm run build:bundle`, which compiles `scirocco-service` and `scirocco-cli` and stages them as Tauri sidecars (`src-tauri/binaries/*-<triple>`). `build.rs` creates placeholder sidecars so plain `cargo build` and `cargo test` work without running the staging script first.

To build and silently install an updated Windows bundle locally:

```sh
npm run upgrade
```

## Repository layout

```text
src/                       Preact + Tailwind v4 UI
  app.tsx                  app state, polling, shortcuts, tray event wiring
  components/              Rail, Sidebar, StatusPanel, TemplatePicker, ThroughputChart, CountryFlag, LoadBar, Brand
  lib/                     Tauri invoke wrappers, lookup helpers, SVG flags, shared types
tests/                     Node unit tests for frontend helpers
src-tauri/src/
  lib.rs                   Tauri commands, connection state machine, tray dispatch
  model.rs                 shared data models and AirVPN defaults
  airvpn.rs                AirVPN status API and public IP lookup with fallbacks
  latency.rs               ICMP latency probing
  config.rs                profile parsing/validation/rendering, fingerprinting, atomic settings persistence
  wireguard.rs             tool resolution, config validation, WireGuard process control, dump parsing
  service.rs               JSON line protocol, Windows named pipe / SCM and Linux Unix socket / systemd
  killswitch.rs            WFP (Windows) and nftables (Linux) kill switch rules
  watchdog.rs              auto-failover watchdog for missed/stale handshakes and high load
  notify.rs                desktop failover notifications
  tray.rs                  tray icon and menu
  bin/scirocco-service.rs  privileged helper service entry point
  bin/scirocco-cli.rs      CLI sidecar
```
