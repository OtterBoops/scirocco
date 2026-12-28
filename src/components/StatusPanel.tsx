import { useEffect, useState } from 'preact/hooks'
import { CountryFlag } from './CountryFlag'
import { TemplatePicker } from './TemplatePicker'
import { ThroughputChart } from './ThroughputChart'
import { format_bytes, format_rate, format_uptime } from '../lib/lookup'
import type { StatusPanelProps, TunnelEventKind, TunnelState } from '../lib/types'

const ZOOMS = [0.85, 0.9, 1, 1.1, 1.25]
const WG_PORTS = [1637, 443, 51820, 2018]
const WINDOWS = [2, 5, 10]
const SAMPLES_PER_MINUTE = 30

const format_age = (secs: number | null) => {
  if (secs === null) return '-'
  const whole = Math.max(0, Math.floor(secs))
  if (whole < 60) return `${whole}s ago`
  const mins = Math.floor(whole / 60)
  const rem = whole % 60
  if (mins < 60) return rem === 0 ? `${mins}m ago` : `${mins}m ${rem}s ago`
  const hours = Math.floor(mins / 60)
  return `${hours}h ${mins % 60}m ago`
}

const file_name = (path: string | null | undefined) => {
  if (!path) return null
  const parts = path.split(/[\\/]/)
  return parts[parts.length - 1] || path
}

const pill_tone: Record<TunnelState, string> = {
  disconnected: 'bg-white/[0.06] text-muted',
  connecting: 'bg-warn/15 text-warn',
  disconnecting: 'bg-warn/15 text-warn',
  connected: 'bg-ok/15 text-ok',
  error: 'bg-bad/15 text-bad',
}

const pill_text: Record<TunnelState, string> = {
  disconnected: 'Idle',
  connecting: 'Connecting',
  disconnecting: 'Stopping',
  connected: 'Connected',
  error: 'Error',
}

const event_tone: Record<TunnelEventKind, string> = {
  connect: 'text-ok',
  disconnect: 'text-muted',
  failover: 'text-warn',
  drop: 'text-bad',
  error: 'text-bad',
}

const event_label: Record<TunnelEventKind, string> = {
  connect: 'connect',
  disconnect: 'disconnect',
  failover: 'failover',
  drop: 'drop',
  error: 'error',
}

const format_event_time = (ts: number) => {
  const date = new Date(ts)
  const h = String(date.getHours()).padStart(2, '0')
  const m = String(date.getMinutes()).padStart(2, '0')
  const s = String(date.getSeconds()).padStart(2, '0')
  return `${h}:${m}:${s}`
}

const Toggle = ({
  label,
  hint,
  checked,
  on_change,
  first,
}: {
  label: string
  hint: string
  checked: boolean
  on_change: (value: boolean) => void
  first?: boolean
}) => (
  <div class={`flex items-center justify-between gap-4 py-2.5 ${first ? '' : 'border-t border-white/[0.06]'}`}>
    <div class="min-w-0">
      <div class="text-[13px] text-text">{label}</div>
      <div class="text-[11px] text-dim">{hint}</div>
    </div>
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => on_change(!checked)}
      class={`relative h-5 w-9 shrink-0 rounded-full transition-colors ${
        checked ? 'bg-accent' : 'bg-white/[0.12]'
      }`}
    >
      <span
        class={`absolute left-0 top-0.5 h-4 w-4 rounded-full bg-white transition-transform ${
          checked ? 'translate-x-[18px]' : 'translate-x-0.5'
        }`}
      />
    </button>
  </div>
)

const SettingsView = (props: StatusPanelProps) => {
  const {
    settings,
    env,
    busy,
    on_import,
    on_import_api_key,
    on_save,
    on_enable_service,
    on_zoom,
    on_autostart,
    on_launch_prefs,
    on_wg_port,
    on_auto_failover,
    on_kill_switch,
    on_notify_on_failover,
    on_routing,
    on_check_updates,
    on_install_update,
    update_info,
    checking_update,
    installing_update,
    on_service_control,
  } = props
  const has_wireguard = env !== null && (env.wireguard_exe !== null || env.wg_exe !== null)
  const needs_service = has_wireguard && !env.service_running && !env.elevated
  const current_zoom = settings?.zoom ?? 1
  const current_port = settings?.wg_port ?? 1637

  const saved_excluded = (settings?.excluded_cidrs ?? []).join(', ')
  const saved_dns = settings?.dns_override ?? ''
  const saved_mtu = settings?.mtu_override != null ? String(settings.mtu_override) : ''

  const [excluded_text, set_excluded_text] = useState(saved_excluded)
  const [dns_text, set_dns_text] = useState(saved_dns)
  const [mtu_text, set_mtu_text] = useState(saved_mtu)
  const [routing_error, set_routing_error] = useState<string | null>(null)

  useEffect(() => {
    set_excluded_text(saved_excluded)
  }, [saved_excluded])

  useEffect(() => {
    set_dns_text(saved_dns)
  }, [saved_dns])

  useEffect(() => {
    set_mtu_text(saved_mtu)
  }, [saved_mtu])

  const routing_dirty =
    excluded_text.trim() !== saved_excluded.trim() ||
    dns_text.trim() !== saved_dns.trim() ||
    mtu_text.trim() !== saved_mtu.trim()

  const toggle_allow_lan = async (enabled: boolean) => {
    set_routing_error(null)
    const err = await on_routing(
      enabled,
      settings?.excluded_cidrs ?? [],
      settings?.dns_override ?? null,
      settings?.mtu_override ?? null,
    )
    if (err) set_routing_error(err)
  }

  const save_routing = async () => {
    set_routing_error(null)
    const cidrs = excluded_text
      .split(/[,\n]/)
      .map((part) => part.trim())
      .filter((part) => part.length > 0)
    const dns = dns_text.trim().length > 0 ? dns_text.trim() : null
    const mtu_trimmed = mtu_text.trim()
    let mtu: number | null = null
    if (mtu_trimmed.length > 0) {
      if (!/^\d+$/.test(mtu_trimmed)) {
        set_routing_error('MTU must be a positive integer (1280-9000)')
        return
      }
      mtu = Number(mtu_trimmed)
    }
    const err = await on_routing(settings?.allow_lan ?? false, cidrs, dns, mtu)
    if (err) set_routing_error(err)
  }

  return (
    <div class="flex h-full min-h-0 flex-col gap-3 overflow-y-auto p-4 [scrollbar-width:thin] [scrollbar-color:var(--color-line)_transparent]">
      <div>
        <h1 class="text-[15px] font-semibold tracking-tight text-text">Settings</h1>
        <p class="mt-0.5 text-[11px] text-dim">AirVPN credentials, background service and display.</p>
      </div>

      <TemplatePicker
        settings={settings}
        busy={busy}
        on_import={on_import}
        on_import_api_key={on_import_api_key}
        on_save={on_save}
      />

      <section class="rounded-2xl border border-white/[0.07] bg-card px-5 py-4">
        <div class="flex items-center justify-between gap-3">
          <div class="text-[15px] font-semibold text-text">WireGuard port</div>
          <span class="font-mono text-[11px] tabular-nums text-muted">UDP {current_port}</span>
        </div>
        <div class="mt-3 flex gap-1 rounded-lg border border-white/[0.07] bg-ink/50 p-1">
          {WG_PORTS.map((port) => {
            const active = current_port === port
            return (
              <button
                key={port}
                type="button"
                disabled={busy}
                onClick={() => on_wg_port(port)}
                aria-pressed={active}
                class={`flex-1 rounded-md py-1 font-mono text-[11px] font-medium tabular-nums transition-colors disabled:opacity-50 ${
                  active ? 'bg-accent text-[#06222e]' : 'text-dim hover:text-text'
                }`}
              >
                {port}
              </button>
            )
          })}
        </div>
        <p class="mt-2 text-[11px] text-dim">
          Applied to every connect, pin, and auto-connect. Switching while connected warm-swaps the live tunnel.
        </p>
        <div class="mt-3">
          <Toggle
            label="Auto-failover"
            hint="Warm-swap to another server in the same country if handshake stalls or load spikes"
            checked={settings?.auto_failover ?? true}
            on_change={on_auto_failover}
          />
          <Toggle
            label="Kill switch"
            hint="Block outbound traffic outside the tunnel if the VPN drops unexpectedly"
            checked={settings?.kill_switch ?? false}
            on_change={on_kill_switch}
          />
          <Toggle
            label="Notify on failover or drop"
            hint="Show a desktop notification when auto-failover swaps servers or the tunnel drops"
            checked={settings?.notify_on_failover ?? true}
            on_change={on_notify_on_failover}
          />
        </div>
      </section>

      <section class="rounded-2xl border border-white/[0.07] bg-card p-5">
        <div class="text-[15px] font-semibold text-text">Routing & DNS</div>
        <div class="mt-1">
          <Toggle
            first
            label="Allow local network (LAN)"
            hint="Bypass the VPN and kill switch for RFC1918 and link-local subnets (10/8, 172.16/12, 192.168/16, 169.254/16, fe80::/10)."
            checked={settings?.allow_lan ?? false}
            on_change={(value) => void toggle_allow_lan(value)}
          />
        </div>

        <div class="mt-3 space-y-2.5 border-t border-white/[0.06] pt-3">
          <label class="block">
            <span class="mb-1 block text-[11px] text-dim">Excluded CIDRs</span>
            <input
              type="text"
              value={excluded_text}
              spellcheck={false}
              placeholder="Optional, comma-separated (e.g. 100.64.0.0/10, 203.0.113.5/32)"
              onInput={(event) => {
                set_routing_error(null)
                set_excluded_text(event.currentTarget.value)
              }}
              class="w-full rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2 font-mono text-[11px] text-muted placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/20"
            />
          </label>

          <label class="block">
            <span class="mb-1 block text-[11px] text-dim">DNS override</span>
            <input
              type="text"
              value={dns_text}
              spellcheck={false}
              placeholder="Profile / AirVPN default (10.128.0.1, fd7d:76ee:e68f:a993::1)"
              onInput={(event) => {
                set_routing_error(null)
                set_dns_text(event.currentTarget.value)
              }}
              class="w-full rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2 font-mono text-[11px] text-muted placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/20"
            />
          </label>

          <label class="block">
            <span class="mb-1 block text-[11px] text-dim">MTU override</span>
            <input
              type="text"
              inputMode="numeric"
              value={mtu_text}
              spellcheck={false}
              placeholder="Profile / AirVPN default (1320)"
              onInput={(event) => {
                set_routing_error(null)
                set_mtu_text(event.currentTarget.value)
              }}
              class="w-full rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2 font-mono text-[11px] text-muted placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/20"
            />
          </label>
        </div>

        <div class="mt-3 flex items-center justify-between gap-3">
          <p class={`text-[11px] leading-relaxed ${routing_error ? 'text-bad' : 'text-dim'}`}>
            {routing_error ?? 'Changes while connected trigger a clean reconnect.'}
          </p>
          <button
            type="button"
            onClick={() => void save_routing()}
            disabled={busy || !routing_dirty}
            class="shrink-0 rounded-lg bg-accent px-4 py-1.5 text-[13px] font-semibold text-[#06222e] transition-colors hover:bg-accent-soft disabled:cursor-not-allowed disabled:opacity-40"
          >
            Save
          </button>
        </div>
      </section>

      <section class="rounded-2xl border border-white/[0.07] bg-card p-5">
        <div class="flex items-center justify-between gap-3">
          <div class="text-[15px] font-semibold text-text">UI zoom</div>
          <span class="font-mono text-[11px] tabular-nums text-muted">{Math.round(current_zoom * 100)}%</span>
        </div>
        <div class="mt-3 flex gap-1 rounded-lg border border-white/[0.07] bg-ink/50 p-1">
          {ZOOMS.map((factor) => {
            const active = Math.abs(factor - current_zoom) < 0.001
            return (
              <button
                key={factor}
                type="button"
                onClick={() => on_zoom(factor)}
                aria-pressed={active}
                class={`flex-1 rounded-md py-1 text-[11px] font-medium tabular-nums transition-colors ${
                  active ? 'bg-accent text-[#06222e]' : 'text-dim hover:text-text'
                }`}
              >
                {Math.round(factor * 100)}%
              </button>
            )
          })}
        </div>
        <p class="mt-2 text-[11px] text-dim">Ctrl+= to zoom in, Ctrl+- out, Ctrl+0 to reset.</p>
      </section>

      <section class="rounded-2xl border border-white/[0.07] bg-card px-5 py-4">
        <div class="text-[15px] font-semibold text-text">Startup</div>
        <div class="mt-1">
          <Toggle
            first
            label="Launch on login"
            hint="Start Scirocco when you sign in to Windows."
            checked={settings?.autostart ?? false}
            on_change={on_autostart}
          />
          <Toggle
            label="Start minimized to tray"
            hint="Open straight into the tray without showing the window."
            checked={settings?.start_minimized ?? false}
            on_change={(value) => on_launch_prefs(value, settings?.auto_connect ?? false)}
          />
          <Toggle
            label="Auto-connect on launch"
            hint={
              settings?.last_target
                ? `Reconnect to ${settings.last_target.label} when Scirocco starts.`
                : 'Reconnect to the last server when Scirocco starts.'
            }
            checked={settings?.auto_connect ?? false}
            on_change={(value) => on_launch_prefs(settings?.start_minimized ?? false, value)}
          />
        </div>
      </section>

      <section class="rounded-2xl border border-white/[0.07] bg-card p-5">
        <div class="flex items-center justify-between gap-3">
          <div class="text-[15px] font-semibold text-text">Updates</div>
          <span class="font-mono text-[11px] tabular-nums text-dim">v{__APP_VERSION__}</span>
        </div>
        <p class={`mt-1 text-[11px] ${update_info?.error ? 'text-warn' : 'text-dim'}`}>
          {update_info === null
            ? 'Updates ship through GitHub releases.'
            : update_info.error
              ? `Could not check: ${update_info.error}`
              : update_info.available
                ? `Version ${update_info.version} is available.`
                : 'Scirocco is up to date.'}
        </p>
        <div class="mt-3 flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={on_check_updates}
            disabled={checking_update || installing_update}
            class="rounded-lg border border-white/[0.09] bg-white/[0.04] px-3 py-1.5 text-[13px] font-medium text-text transition-colors hover:bg-white/[0.08] disabled:opacity-50"
          >
            {checking_update ? 'Checking…' : 'Check for updates'}
          </button>
          {update_info?.available && (
            <button
              type="button"
              onClick={on_install_update}
              disabled={checking_update || installing_update}
              class="rounded-lg bg-accent px-3 py-1.5 text-[13px] font-semibold text-[#06222e] transition-colors hover:bg-accent-soft disabled:opacity-50"
            >
              {installing_update ? 'Installing…' : `Install v${update_info.version}`}
            </button>
          )}
        </div>
      </section>

      <section class="rounded-2xl border border-white/[0.07] bg-card p-5">
        <div class="flex items-center justify-between gap-3">
          <div class="text-[15px] font-semibold text-text">Background service</div>
          <span
            class={`shrink-0 rounded-pill px-2 py-0.5 font-mono text-[10px] uppercase tracking-[0.1em] ${
              env?.service_running ? 'bg-ok/15 text-ok' : 'bg-warn/15 text-warn'
            }`}
          >
            {env?.service_running ? 'Running' : 'Stopped'}
          </span>
        </div>
        <p class="mt-1 text-[11px] leading-relaxed text-dim">
          {env === null
            ? 'Checking…'
            : env.service_running
              ? 'SciroccoService is running - connects never prompt for UAC.'
              : env.elevated
                ? 'Not registered, but this app is elevated so it can drive WireGuard directly.'
                : 'Not registered. One UAC prompt installs it for good.'}
        </p>

        {needs_service && (
          <button
            type="button"
            onClick={on_enable_service}
            disabled={busy}
            class="mt-3 w-full rounded-lg border border-warn/40 bg-warn/10 px-3 py-2 text-[11px] font-medium text-warn transition-colors hover:bg-warn/20 disabled:opacity-50"
          >
            Enable background service (one-time UAC)
          </button>
        )}

        <div class="mt-3 flex flex-wrap gap-1.5">
          {(['start', 'stop', 'restart', 'uninstall'] as const).map((action) => (
            <button
              key={action}
              type="button"
              onClick={() => on_service_control(action)}
              disabled={
                busy ||
                (action === 'start' && env?.service_running === true) ||
                (action === 'stop' && env?.service_running === false)
              }
              class={`rounded-lg border px-3 py-1.5 text-[11px] font-medium capitalize transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${
                action === 'uninstall'
                  ? 'border-bad/30 text-bad hover:bg-bad/10'
                  : 'border-white/[0.09] bg-white/[0.04] text-text hover:bg-white/[0.08]'
              }`}
            >
              {action}
            </button>
          ))}
        </div>

        <dl class="mt-3 grid grid-cols-1 gap-x-6 gap-y-1.5 border-t border-white/[0.06] pt-3 text-[11px] sm:grid-cols-2">
          <div class="flex justify-between gap-3">
            <dt class="text-dim">WireGuard</dt>
            <dd class="truncate font-mono text-muted">{file_name(env?.wireguard_exe) ?? 'not found'}</dd>
          </div>
          <div class="flex justify-between gap-3">
            <dt class="text-dim">wg.exe</dt>
            <dd class="truncate font-mono text-muted">{file_name(env?.wg_exe) ?? 'not found'}</dd>
          </div>
          <div class="flex justify-between gap-3">
            <dt class="text-dim">Elevated</dt>
            <dd class="font-mono text-muted">{env?.elevated ? 'yes' : 'no'}</dd>
          </div>
          <div class="flex justify-between gap-3">
            <dt class="text-dim">Tunnel</dt>
            <dd class="font-mono text-muted">scirocco</dd>
          </div>
        </dl>
      </section>
    </div>
  )
}

export const StatusPanel = (props: StatusPanelProps) => {
  const {
    tab,
    snapshot,
    target,
    env,
    settings,
    country,
    samples,
    events,
    busy,
    on_connect,
    on_disconnect,
    on_unlock_network,
  } = props
  const [now, set_now] = useState(() => Date.now())
  const [started_at, set_started_at] = useState<number | null>(null)
  const [window_minutes, set_window_minutes] = useState(5)
  const [copied, set_copied] = useState(false)

  const connected = snapshot.state === 'connected'
  const engaged = connected || snapshot.state === 'connecting' || snapshot.state === 'disconnecting'

  useEffect(() => {
    if (connected) set_started_at((current) => current ?? Date.now())
    else set_started_at(null)
  }, [connected])

  useEffect(() => {
    if (!connected && snapshot.state !== 'connecting') return
    set_now(Date.now())
    const id = window.setInterval(() => set_now(Date.now()), 1000)
    return () => window.clearInterval(id)
  }, [connected, snapshot.state])

  if (tab === 'settings') return <SettingsView {...props} />

  const windowed = samples.slice(-window_minutes * SAMPLES_PER_MINUTE)
  const latest = windowed.length > 0 ? windowed[windowed.length - 1] : { down: 0, up: 0 }
  const uptime = started_at === null ? '00:00:00' : format_uptime((now - started_at) / 1000)

  const title = connected
    ? (snapshot.server_label ?? snapshot.location ?? 'Protected')
    : snapshot.state === 'connecting'
      ? 'Connecting…'
      : snapshot.state === 'disconnecting'
        ? 'Disconnecting…'
        : snapshot.state === 'error'
          ? 'Connection failed'
          : (target?.label ?? 'Not connected')

  const subtitle = connected
    ? (snapshot.location ?? 'Tunnel is up')
    : snapshot.state === 'error'
      ? (snapshot.error ?? 'See Settings for details')
      : target
        ? target.region
        : 'Choose a location, or use Fastest server'

  const cta_label = busy
    ? 'Working…'
    : snapshot.state === 'disconnecting'
      ? 'Stopping…'
      : engaged
        ? 'Disconnect'
        : 'Connect'

  const active_endpoint = snapshot.endpoint ?? target?.endpoint ?? null
  const endpoint = active_endpoint ?? '-'
  const port_match = active_endpoint?.match(/:(\d+)$/)
  const protocol_label = port_match ? `WireGuard · UDP ${port_match[1]}` : 'WireGuard'
  const needs_template = settings !== null && !settings.profile_ready
  const has_wireguard = env !== null && (env.wireguard_exe !== null || env.wg_exe !== null)
  const needs_service = has_wireguard && !env.service_running && !env.elevated
  const missing_wireguard = env !== null && !has_wireguard
  const network_locked =
    snapshot.kill_switch_active && snapshot.state !== 'connected' && snapshot.state !== 'connecting'
  const recent_events = [...events].reverse()

  const copy_diagnostics = async () => {
    const lines = [
      `Scirocco v${__APP_VERSION__}`,
      `Generated: ${new Date().toISOString()}`,
      `State: ${snapshot.state}`,
      `Endpoint: ${snapshot.endpoint ?? '-'}`,
      `Server: ${snapshot.server_label ?? '-'}`,
      `Location: ${snapshot.location ?? '-'}`,
      `Public IP: ${snapshot.public_ip ?? '-'}`,
      `Handshake: ${format_age(snapshot.handshake_age_secs)}`,
      `WG port: ${settings?.wg_port ?? '-'}`,
      `Auto-failover: ${settings?.auto_failover ? 'on' : 'off'}`,
      `Kill switch: ${settings?.kill_switch ? 'on' : 'off'}`,
      `Failover notifications: ${settings?.notify_on_failover ? 'on' : 'off'}`,
      `Service running: ${env ? (env.service_running ? 'yes' : 'no') : 'unknown'}`,
      `Elevated: ${env ? (env.elevated ? 'yes' : 'no') : 'unknown'}`,
      '',
      `Recent activity (${events.length}):`,
      ...(events.length === 0
        ? ['(none)']
        : events.map((ev) => `${new Date(ev.ts).toISOString()} [${ev.kind}] ${ev.message}`)),
    ]
    try {
      await navigator.clipboard.writeText(lines.join('\n'))
      set_copied(true)
      window.setTimeout(() => set_copied(false), 2000)
    } catch {
      set_copied(false)
    }
  }

  return (
    <div class="flex h-full min-h-0 flex-col gap-3 overflow-y-auto p-4 [scrollbar-width:thin] [scrollbar-color:var(--color-line)_transparent]">
      {network_locked && (
        <div class="flex items-center justify-between gap-3 rounded-xl border border-bad/35 bg-bad/10 px-4 py-2.5">
          <div class="min-w-0">
            <div class="text-[12px] font-semibold text-bad">Network locked</div>
            <div class="text-[11px] text-bad/80">
              The kill switch is blocking outbound traffic while the tunnel is disconnected.
            </div>
          </div>
          <button
            type="button"
            onClick={on_unlock_network}
            disabled={busy}
            class="shrink-0 rounded-lg border border-bad/40 bg-bad/15 px-3 py-1.5 text-[11px] font-semibold text-bad transition-colors hover:bg-bad/25 disabled:cursor-not-allowed disabled:opacity-50"
          >
            Unlock network
          </button>
        </div>
      )}

      {missing_wireguard && (
        <div class="rounded-xl border border-bad/30 bg-bad/10 px-3.5 py-2 text-[11px] text-bad">
          WireGuard is not installed. Install it, or drop wireguard.exe next to the app.
        </div>
      )}

      <section class="flex items-center gap-3.5 rounded-2xl border border-white/[0.07] bg-card px-5 py-3.5">
        <span
          class={`flex shrink-0 items-center gap-1.5 rounded-pill px-2 py-1 text-[11px] font-medium ${pill_tone[snapshot.state]}`}
        >
          <span class="h-1.5 w-1.5 rounded-full bg-current" />
          {pill_text[snapshot.state]}
        </span>

        {country !== null && <CountryFlag code={country} size={20} class="ring-white/15" />}

        <div class="min-w-0 flex-1">
          <div class="truncate text-[20px] font-semibold leading-tight tracking-tight text-text">{title}</div>
          <div
            class={`truncate text-[11px] ${snapshot.state === 'error' ? 'text-bad/90' : 'text-muted'}`}
          >
            {subtitle}
          </div>
        </div>

        <div class="shrink-0 text-right">
          <div class="font-mono text-[20px] leading-none tabular-nums text-text">{uptime}</div>
          <div class="mt-1 text-[10px] uppercase tracking-[0.16em] text-dim">Session</div>
        </div>

        <button
          type="button"
          onClick={engaged ? on_disconnect : on_connect}
          disabled={busy}
          class={`shrink-0 rounded-lg px-4 py-2 text-[13px] font-semibold transition-all duration-200 disabled:cursor-not-allowed disabled:opacity-50 ${
            engaged
              ? 'border border-white/[0.09] bg-white/[0.04] text-text hover:bg-white/[0.07]'
              : 'bg-accent text-[#06222e] shadow-[0_8px_24px_-10px_rgba(56,189,248,0.7)] hover:bg-accent-soft'
          }`}
        >
          {cta_label}
        </button>
      </section>

      {(needs_template || needs_service) && (
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-xl border border-warn/25 bg-warn/[0.07] px-3.5 py-2">
          <span class="text-[11px] text-warn">
            {needs_template ? 'No AirVPN credentials yet.' : 'Background service is not running.'}
          </span>
          <span class="text-[11px] text-warn/70">
            {needs_template ? 'Import a .conf in Settings (Ctrl+3).' : 'Enable it in Settings (Ctrl+3).'}
          </span>
        </div>
      )}

      <section class="flex min-h-[180px] flex-1 flex-col rounded-2xl border border-white/[0.07] bg-card px-5 pb-3 pt-3.5">
        <div class="flex items-center justify-between gap-3">
          <span class="text-[11px] font-semibold uppercase tracking-[0.14em] text-dim">Throughput</span>
          <div class="flex items-center gap-1">
            {WINDOWS.map((minutes) => (
              <button
                key={minutes}
                type="button"
                onClick={() => set_window_minutes(minutes)}
                aria-pressed={window_minutes === minutes}
                class={`rounded-md px-1.5 py-0.5 text-[10px] font-medium tabular-nums transition-colors ${
                  window_minutes === minutes
                    ? 'bg-accent/15 text-accent'
                    : 'text-dim hover:text-muted'
                }`}
              >
                {minutes}m
              </button>
            ))}
          </div>
          <span class="flex items-baseline gap-4 font-mono text-[13px] tabular-nums">
            <span class="text-accent">↓ {format_rate(latest.down)}</span>
            <span class="text-ok">↑ {format_rate(latest.up)}</span>
          </span>
        </div>
        <div class="mt-2.5 min-h-0 flex-1">
          <ThroughputChart samples={windowed} height="100%" class="h-full w-full" />
        </div>
        <div class="mt-2 flex items-baseline justify-between font-mono text-[11px] tabular-nums text-dim">
          <span>total ↓ {format_bytes(snapshot.rx_bytes)}</span>
          <span>total ↑ {format_bytes(snapshot.tx_bytes)}</span>
        </div>
      </section>

      <div class="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
        <div class="rounded-xl border border-white/[0.06] bg-card px-3.5 py-2.5">
          <div class="text-[10px] uppercase tracking-[0.14em] text-dim">Public IP</div>
          <div class="mt-1 truncate font-mono text-[13px] tabular-nums text-text">{snapshot.public_ip ?? '-'}</div>
        </div>
        <div class="rounded-xl border border-white/[0.06] bg-card px-3.5 py-2.5">
          <div class="text-[10px] uppercase tracking-[0.14em] text-dim">Protocol</div>
          <div class="mt-1 truncate text-[13px] text-text">{protocol_label}</div>
        </div>
        <div class="rounded-xl border border-white/[0.06] bg-card px-3.5 py-2.5">
          <div class="text-[10px] uppercase tracking-[0.14em] text-dim">Handshake</div>
          <div class="mt-1 truncate font-mono text-[13px] tabular-nums text-text">
            {format_age(snapshot.handshake_age_secs)}
          </div>
        </div>
        <div class="rounded-xl border border-white/[0.06] bg-card px-3.5 py-2.5">
          <div class="text-[10px] uppercase tracking-[0.14em] text-dim">Endpoint</div>
          <div class="mt-1 truncate font-mono text-[11px] tabular-nums text-text">{endpoint}</div>
        </div>
      </div>

      <section class="shrink-0 rounded-2xl border border-white/[0.07] bg-card px-4 py-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex items-baseline gap-2">
            <span class="text-[11px] font-semibold uppercase tracking-[0.14em] text-dim">Recent activity</span>
            {events.length > 0 && (
              <span class="font-mono text-[10px] tabular-nums text-dim">{events.length}</span>
            )}
          </div>
          <button
            type="button"
            onClick={() => void copy_diagnostics()}
            class="rounded-md border border-white/[0.08] bg-white/[0.03] px-2 py-0.5 text-[11px] font-medium text-muted transition-colors hover:bg-white/[0.08] hover:text-text"
          >
            {copied ? 'Copied' : 'Copy diagnostics'}
          </button>
        </div>

        {recent_events.length === 0 ? (
          <p class="mt-2 text-[11px] text-dim">No tunnel activity yet.</p>
        ) : (
          <ul class="mt-2 max-h-32 space-y-1 overflow-y-auto pr-1 [scrollbar-width:thin] [scrollbar-color:var(--color-line)_transparent]">
            {recent_events.map((ev, index) => (
              <li key={`${ev.ts}-${index}`} class="flex items-baseline gap-2 text-[11px] leading-snug">
                <span class="shrink-0 font-mono text-[10px] tabular-nums text-dim">
                  {format_event_time(ev.ts)}
                </span>
                <span
                  class={`shrink-0 font-mono text-[10px] uppercase tracking-[0.08em] ${event_tone[ev.kind] ?? 'text-muted'}`}
                >
                  {event_label[ev.kind] ?? ev.kind}
                </span>
                <span class="min-w-0 flex-1 break-words text-muted">{ev.message}</span>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  )
}
