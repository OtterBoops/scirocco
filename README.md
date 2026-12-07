# Scirocco

Windows desktop client for AirVPN's WireGuard endpoints. Tauri v2 (Rust) shell, Preact + Tailwind v4 frontend.

## What it does

- Pulls the live server list from `https://airvpn.org/api/status/` — country, city, load, health, entry IPv4.
- Talks to a small `LocalSystem` helper service over a named pipe, so connecting and disconnecting never raises a UAC prompt.
- Rewrites the `Endpoint` line of a WireGuard template you export from AirVPN, and leaves every key byte-identical. The generated config lives in the app data dir, never in the repo.
- Swaps regions without dropping the adapter: when the tunnel is already up and the template has not changed, it moves the peer endpoint with `wg set` instead of tearing the tunnel down.
- Drives WireGuardNT through `wireguard.exe /installtunnelservice` and `/uninstalltunnelservice`, reads handshake and traffic counters from `wg.exe show <name> dump`, and looks up the public IP through `api.ipify.org`.
- Tray menu: connection status, Quick Connect, pinned presets, Connect, Disconnect, Show / Hide, Quit.

## Requirements

- Windows 10/11. `wireguard.exe` and `wg.exe` ship in `src-tauri/resources/` and are resolved from there first, falling back to `Program Files\WireGuard`.
- One-time elevation to register the helper service (`SciroccoService`). The installer does it, or the "Enable service" button in the app does it through a single UAC prompt.
- An AirVPN account and a WireGuard config export. The client looks for `%USERPROFILE%\Downloads\AirVPN_All-servers_UDP-1637-Entry3.conf` on first run; any `.conf` can be selected in the UI.

## Elevation model

Installing a WireGuard tunnel is a system-level operation, so the GUI never does it itself:

```
Scirocco.exe (unprivileged)  --JSON over \\.\pipe\scirocco-service-->  scirocco-service.exe (LocalSystem)
                                                                        |-- wireguard.exe /installtunnelservice
                                                                        |-- wg.exe show <tunnel> dump
                                                                        |-- wg.exe set <tunnel> peer <key> endpoint
```

- The pipe DACL grants `Authenticated Users` generic read/write, so any local process in the interactive session can drive the service. That is the same trade-off Eddie makes with `Eddie-Service-Elevated`: the service accepts a config path and runs `wireguard.exe` as SYSTEM, so a local attacker who can already run code as the user can install a tunnel. It buys zero-UAC connects for every normal use.
- Requests are one JSON object per line: `{"op":"ping"}`, `{"op":"install","conf":"C:\\...\\scirocco.conf"}`, `{"op":"uninstall","name":"scirocco"}`, `{"op":"show","name":"scirocco"}`, `{"op":"set_endpoint","name":"scirocco","pubkey":"...","endpoint":"1.2.3.4:1637"}`. Replies are `{"ok":true}` or `{"ok":false,"error":"..."}`, with `stats` on `show`.
- If the service isn't running and the app is elevated, it shells out to `wireguard.exe`/`wg.exe` directly. If neither is true, the connect path returns an actionable error and the status panel offers the one-click service install.
- `scirocco-service.exe --console` serves the same pipe as a plain foreground process, `--ping` checks whether the pipe answers, and `--install` / `--uninstall` register or remove the service (both need elevation).

## Development

```
npm install
npm run build        # typecheck + bundle the frontend
npm run tauri dev    # frontend dev server + the desktop shell
cd src-tauri && cargo check
```

`npm run build` only produces `dist/`. To produce the executable:

```
cd src-tauri && cargo build          # debug binary at target/debug/scirocco.exe
npm run tauri build                  # installer under target/release/bundle/nsis
```

`tauri build` runs `npm run build:bundle`, which builds the service binary and stages it as the sidecar Tauri bundles next to the app. The checked-in `installer.nsh` registers and starts `SciroccoService` after install, and stops and deletes it on uninstall. It also stops and removes the previous service registration and any leftover AirVPN binaries, so this build upgrades an earlier install in place.

`src-tauri/binaries/scirocco-service-<triple>.exe` is generated: `build.rs` writes a placeholder so plain `cargo build` and `cargo test` work before the service binary exists, and the staging script overwrites it with the real binary for release builds.

## Updating

```
npm run upgrade
```

Builds the NSIS bundle, runs the setup with `/S`, and relaunches the app — no wizard, no UAC ceremony beyond the installer's own prompt.

## Layout

```
src/                  Preact UI
  app.tsx             state, polling, tray event wiring
  components/         Sidebar, StatusPanel, TemplatePicker
  lib/                invoke wrappers and shared types
src-tauri/src/
  lib.rs              commands, connection state machine, tray dispatch
  airvpn.rs           AirVPN status API and public IP lookup
  config.rs           template resolution, Endpoint rewrite, settings persistence
  wireguard.rs        tool resolution, wireguard.exe / wg.exe process control, dump parsing
  service.rs          pipe protocol, service client, LocalSystem pipe server, SCM plumbing
  tray.rs             tray icon and menu
  bin/scirocco-service.rs   the helper service entry point
```

## Notes

- Endpoint ports are always `1637` (AirVPN's UDP entry port for the pinned presets); the port is taken from the config you point at.
- `wg show` output is parsed for the handshake timestamp and byte counters only. Key material is never read into the UI, logged, or stored.
- The tunnel service name is fixed as `scirocco`, so a cold connect replaces the previous service; a warm one just moves the endpoint.
