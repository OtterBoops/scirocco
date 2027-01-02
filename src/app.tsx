import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import { useEffect, useMemo, useRef, useState } from 'preact/hooks'
import { Rail } from './components/Rail'
import { Sidebar } from './components/Sidebar'
import { StatusPanel } from './components/StatusPanel'
import type { ThroughputSample } from './components/ThroughputChart'
import * as api from './lib/api'
import { country_of_endpoint, host_of } from './lib/lookup'
import type {
  EnvInfo,
  FastestPick,
  Preset,
  Selection,
  Server,
  Settings,
  Tab,
  TunnelEvent,
  TunnelSnapshot,
  UpdateInfo,
} from './lib/types'

const idle: TunnelSnapshot = {
  state: 'disconnected',
  endpoint: null,
  server_label: null,
  location: null,
  public_ip: null,
  handshake_age_secs: null,
  rx_bytes: null,
  tx_bytes: null,
  error: null,
  kill_switch_active: false,
}

const MAX_SAMPLES = 300
const MAX_EVENTS = 100
const ZOOM_STEPS = [0.85, 0.9, 1, 1.1, 1.25]

export const App = () => {
  const [servers, set_servers] = useState<Server[]>([])
  const [loading, set_loading] = useState(true)
  const [error, set_error] = useState<string | null>(null)
  const [settings, set_settings] = useState<Settings | null>(null)
  const [env, set_env] = useState<EnvInfo | null>(null)
  const [snapshot, set_snapshot] = useState<TunnelSnapshot>(idle)
  const [selection, set_selection] = useState<Selection | null>(null)
  const [busy, set_busy] = useState(false)
  const [tab, set_tab] = useState<Tab>('pinned')
  const [rail_expanded, set_rail_expanded] = useState(false)
  const [search_signal, set_search_signal] = useState(0)
  const [samples, set_samples] = useState<ThroughputSample[]>([])
  const [events, set_events] = useState<TunnelEvent[]>([])
  const [latency, set_latency] = useState<Record<string, number>>({})
  const [update_info, set_update_info] = useState<UpdateInfo | null>(null)
  const [checking_update, set_checking_update] = useState(false)
  const [installing_update, set_installing_update] = useState(false)

  const last_bytes = useRef<{ rx: number; tx: number; at: number } | null>(null)
  const measured_or_inflight = useRef<Set<string>>(new Set())

  const refresh = async () => {
    set_loading(true)
    set_error(null)
    measured_or_inflight.current.clear()
    try {
      set_servers(await api.fetchServers())
    } catch (e) {
      set_error(String(e))
    } finally {
      set_loading(false)
    }
  }

  useEffect(() => {
    void refresh()
    api.loadSettings().then(set_settings).catch((e) => set_error(String(e)))
    api.loadEnv().then(set_env).catch(() => undefined)
    api.getEvents().then(set_events).catch(() => undefined)
  }, [])

  useEffect(() => {
    let alive = true
    let in_flight = false
    const tick = async () => {
      if (in_flight) return
      in_flight = true
      try {
        const next = await api.snapshot()
        if (alive) set_snapshot(next)
      } catch {
        return
      } finally {
        in_flight = false
      }
    }
    void tick()
    const id = window.setInterval(tick, 2000)
    return () => {
      alive = false
      window.clearInterval(id)
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    let stop = () => undefined as void

    void listen<TunnelSnapshot>('tunnel://state', (event) => {
      if (!cancelled) set_snapshot(event.payload)
    }).then((unlisten) => {
      if (cancelled) unlisten()
      else stop = unlisten
    })

    return () => {
      cancelled = true
      stop()
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    let stop = () => undefined as void

    void listen<TunnelEvent>('tunnel://event', (event) => {
      if (!cancelled) {
        set_events((current) => [...current, event.payload].slice(-MAX_EVENTS))
      }
    }).then((unlisten) => {
      if (cancelled) unlisten()
      else stop = unlisten
    })

    return () => {
      cancelled = true
      stop()
    }
  }, [])

  useEffect(() => {
    if (snapshot.state !== 'connected' || snapshot.rx_bytes === null || snapshot.tx_bytes === null) {
      last_bytes.current = null
      return
    }

    const at = Date.now()
    const previous = last_bytes.current
    if (!previous) {
      last_bytes.current = { rx: snapshot.rx_bytes, tx: snapshot.tx_bytes, at }
      return
    }

    const seconds = (at - previous.at) / 1000
    if (seconds < 1) return

    last_bytes.current = { rx: snapshot.rx_bytes, tx: snapshot.tx_bytes, at }
    const down = Math.max(0, (snapshot.rx_bytes - previous.rx) / seconds)
    const up = Math.max(0, (snapshot.tx_bytes - previous.tx) / seconds)
    set_samples((current: ThroughputSample[]) => [...current, { down, up }].slice(-MAX_SAMPLES))
  }, [snapshot])

  useEffect(() => {
    if (snapshot.state === 'disconnected' || snapshot.state === 'error') set_samples([])
  }, [snapshot.state])

  const apply_zoom = async (factor: number) => {
    try {
      const applied = await api.setZoom(factor)
      set_settings((current) => (current ? { ...current, zoom: applied } : current))
    } catch (e) {
      set_error(String(e))
    }
  }

  const step_zoom = (direction: 1 | -1) => {
    const current = settings?.zoom ?? 1
    const next =
      direction > 0
        ? (ZOOM_STEPS.find((step) => step > current + 0.001) ?? ZOOM_STEPS[ZOOM_STEPS.length - 1])
        : ([...ZOOM_STEPS].reverse().find((step) => step < current - 0.001) ?? ZOOM_STEPS[0])
    if (Math.abs(next - current) > 0.001) void apply_zoom(next)
  }

  useEffect(() => {
    const on_key = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.metaKey) return
      const key = event.key.toLowerCase()
      if (key === '=' || key === '+') {
        event.preventDefault()
        step_zoom(1)
        return
      }
      if (key === '-') {
        event.preventDefault()
        step_zoom(-1)
        return
      }
      if (key === '0') {
        event.preventDefault()
        void apply_zoom(1)
        return
      }
      const target = event.target as HTMLElement | null
      const editable =
        target !== null &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      if (editable) return
      if (key === 'b') {
        event.preventDefault()
        set_rail_expanded((expanded) => !expanded)
        return
      }
      if (key === 'f') {
        event.preventDefault()
        set_tab('countries')
        set_search_signal((value) => value + 1)
      } else if (key === '1') {
        event.preventDefault()
        set_tab('pinned')
      } else if (key === '2') {
        event.preventDefault()
        set_tab('countries')
      } else if (key === '3') {
        event.preventDefault()
        set_tab('settings')
      }
    }
    window.addEventListener('keydown', on_key)
    return () => window.removeEventListener('keydown', on_key)
  }, [settings?.zoom])

  const run_connect = async (target: Selection) => {
    set_selection(target)
    set_busy(true)
    try {
      set_snapshot(await api.connect(target.endpoint, target.label, target.region))
    } catch (e) {
      set_error(String(e))
    } finally {
      set_busy(false)
    }
  }

  const quick_connect = async () => {
    const pick =
      fastest?.server ??
      servers
        .filter((server) => server.health.toLowerCase() === 'ok')
        .reduce<Server | null>(
          (acc, server) => (acc === null || server.currentload < acc.currentload ? server : acc),
          null,
        )

    const wg_port = settings?.wg_port ?? 1637
    if (pick) {
      await run_connect({
        kind: 'server',
        id: pick.ip_v4_in3,
        label: pick.public_name,
        region: `${pick.country_name} · ${pick.location}`,
        endpoint: `${pick.ip_v4_in3}:${wg_port}`,
        load: pick.currentload,
      })
      return
    }

    const fallback = settings?.presets[0]
    if (fallback) {
      await run_connect({
        kind: 'preset',
        id: fallback.id,
        label: fallback.label,
        region: fallback.region,
        endpoint: fallback.endpoint,
        load: null,
      })
    }
  }

  const run_disconnect = async () => {
    set_busy(true)
    try {
      set_snapshot(await api.disconnect())
    } catch (e) {
      set_error(String(e))
    } finally {
      set_busy(false)
    }
  }

  const import_conf = async (path: string) => {
    set_busy(true)
    try {
      set_settings(await api.importWgConf(path))
    } catch (e) {
      set_error(String(e))
    } finally {
      set_busy(false)
    }
  }

  const pick_conf = async () => {
    try {
      const file = await open({
        multiple: false,
        directory: false,
        filters: [{ name: 'WireGuard config', extensions: ['conf'] }],
      })
      if (typeof file === 'string') await import_conf(file)
    } catch (e) {
      set_error(String(e))
    }
  }

  const import_from_api_key = async (api_key: string, device: string | null): Promise<boolean> => {
    set_busy(true)
    try {
      set_settings(await api.importFromApiKey(api_key, device))
      return true
    } catch (e) {
      set_error(String(e))
      return false
    } finally {
      set_busy(false)
    }
  }

  const save_credentials = async (
    private_key: string,
    preshared_key: string | null,
    address: string,
  ): Promise<boolean> => {
    set_busy(true)
    try {
      set_settings(
        await api.saveWgCredentials(
          private_key.length > 0 ? private_key : null,
          preshared_key,
          address,
        ),
      )
      return true
    } catch (e) {
      set_error(String(e))
      return false
    } finally {
      set_busy(false)
    }
  }

  const pin = async (preset: Preset) => {
    try {
      set_settings(await api.addPreset(preset))
    } catch (e) {
      set_error(String(e))
    }
  }

  const unpin = async (id: string) => {
    try {
      set_settings(await api.removePreset(id))
    } catch (e) {
      set_error(String(e))
    }
  }

  const measure = async (endpoints: string[]) => {
    const fresh = endpoints.filter((ep) => ep && !measured_or_inflight.current.has(ep))
    if (fresh.length === 0) return
    for (const ep of fresh) measured_or_inflight.current.add(ep)
    try {
      const measured = await api.measureLatency(fresh)
      set_latency((current: Record<string, number>) => ({ ...current, ...measured }))
      for (const ep of fresh) {
        if (measured[ep] === undefined) measured_or_inflight.current.delete(ep)
      }
    } catch {
      for (const ep of fresh) measured_or_inflight.current.delete(ep)
    }
  }

  const toggle_autostart = async (enabled: boolean) => {
    try {
      const applied = await api.setAutostart(enabled)
      set_settings((current) => (current ? { ...current, autostart: applied } : current))
    } catch (e) {
      set_error(String(e))
    }
  }

  const set_launch_prefs = async (start_minimized: boolean, auto_connect: boolean) => {
    try {
      set_settings(await api.setLaunchPrefs(start_minimized, auto_connect))
    } catch (e) {
      set_error(String(e))
    }
  }

  const apply_wg_port = async (port: number) => {
    set_busy(true)
    try {
      set_settings(await api.setWgPort(port))
    } catch (e) {
      set_error(String(e))
    } finally {
      set_busy(false)
    }
  }

  const toggle_auto_failover = async (enabled: boolean) => {
    try {
      set_settings(await api.setAutoFailover(enabled))
    } catch (e) {
      set_error(String(e))
    }
  }

  const toggle_kill_switch = async (enabled: boolean) => {
    set_busy(true)
    try {
      set_settings(await api.setKillSwitch(enabled))
    } catch (e) {
      set_error(String(e))
    } finally {
      set_busy(false)
    }
  }

  const apply_routing_config = async (
    allow_lan: boolean,
    excluded_cidrs: string[],
    dns_override: string | null,
    mtu_override: number | null,
  ): Promise<string | null> => {
    set_busy(true)
    try {
      set_settings(
        await api.setRoutingConfig(allow_lan, excluded_cidrs, dns_override, mtu_override),
      )
      return null
    } catch (e) {
      return String(e)
    } finally {
      set_busy(false)
    }
  }

  const unlock_network = async () => {
    set_busy(true)
    try {
      set_snapshot(await api.unlockNetwork())
    } catch (e) {
      set_error(String(e))
    } finally {
      set_busy(false)
    }
  }

  const toggle_notify_on_failover = async (enabled: boolean) => {
    try {
      set_settings(await api.setNotifyOnFailover(enabled))
    } catch (e) {
      set_error(String(e))
    }
  }
  const service_control = async (action: 'install' | 'start' | 'stop' | 'restart' | 'uninstall') => {
    set_busy(true)
    try {
      set_env(await api.controlService(action))
    } catch (e) {
      set_error(String(e))
    } finally {
      set_busy(false)
    }
  }

  const check_updates = async () => {
    set_checking_update(true)
    try {
      set_update_info(await api.checkUpdates())
    } catch (e) {
      set_update_info({ available: false, version: null, notes: null, error: String(e) })
    } finally {
      set_checking_update(false)
    }
  }

  const install_update = async () => {
    set_installing_update(true)
    try {
      await api.installUpdate()
    } catch (e) {
      set_update_info((prev) => ({
        available: prev?.available ?? false,
        version: prev?.version ?? null,
        notes: prev?.notes ?? null,
        error: String(e),
      }))
    } finally {
      set_installing_update(false)
    }
  }

  const wg_port = settings?.wg_port ?? 1637

  const candidates = useMemo(() => {
    const seen = new Set<string>()
    for (const preset of settings?.presets ?? []) seen.add(preset.endpoint)

    const leaders = new Map<string, Server>()
    for (const server of servers) {
      if (server.health.toLowerCase() !== 'ok') continue
      const current = leaders.get(server.country_code)
      if (!current || server.currentload < current.currentload) {
        leaders.set(server.country_code, server)
      }
    }
    for (const server of leaders.values()) seen.add(`${server.ip_v4_in3}:${wg_port}`)

    return [...seen].slice(0, 48)
  }, [servers, settings?.presets, wg_port])

  const candidate_key = candidates.join('|')

  useEffect(() => {
    if (candidates.length > 0) void measure(candidates)
  }, [candidate_key])

  const fastest = useMemo<FastestPick | null>(() => {
    const healthy = servers.filter(
      (server) => server.health.toLowerCase() === 'ok' && server.currentload < 75,
    )

    const by_host = new Map<string, number>()
    for (const [ep, ms] of Object.entries(latency)) {
      const host = host_of(ep)
      if (host !== null && by_host.get(host) === undefined) by_host.set(host, ms)
    }

    const ranked = healthy
      .map((server) => ({
        server,
        rtt: latency[`${server.ip_v4_in3}:${wg_port}`] ?? by_host.get(server.ip_v4_in3.toLowerCase()),
      }))
      .filter((entry): entry is { server: Server; rtt: number } => entry.rtt !== undefined)
      .sort((a, b) => a.rtt - b.rtt)

    if (ranked.length > 0) return { server: ranked[0].server, rtt: ranked[0].rtt }

    const by_load = healthy.reduce<Server | null>(
      (acc, server) => (acc === null || server.currentload < acc.currentload ? server : acc),
      null,
    )
    return by_load === null ? null : { server: by_load, rtt: null }
  }, [servers, latency, wg_port])

  const active = selection ?? null
  const endpoint = snapshot.endpoint ?? active?.endpoint ?? null
  const country = country_of_endpoint(endpoint, servers)
  const connected = snapshot.state === 'connected'

  const wash = connected
    ? 'radial-gradient(1200px 520px at 50% -10%, rgba(16,185,129,0.18), rgba(13,17,23,0) 70%)'
    : 'radial-gradient(1200px 520px at 50% -10%, rgba(56,189,248,0.11), rgba(13,17,23,0) 70%)'

  return (
    <div class="relative flex h-screen w-screen overflow-hidden bg-ink font-sans text-text">
      <div
        class="pointer-events-none absolute inset-x-0 top-0 h-[560px] transition-all duration-700"
        style={{ background: wash }}
      />
      <div class="relative flex h-full w-full gap-3 p-3">
        <Rail
          tab={tab}
          expanded={rail_expanded}
          on_tab={set_tab}
          on_toggle_expand={() => set_rail_expanded((expanded) => !expanded)}
          on_quit={() => void api.quitApp()}
        />
        <aside class="flex w-[368px] shrink-0 flex-col overflow-hidden rounded-2xl border border-white/[0.07] bg-panel shadow-[0_30px_70px_-40px_rgba(0,0,0,0.95)]">
          <Sidebar
            servers={servers}
            loading={loading}
            error={error}
            presets={settings?.presets ?? []}
            selection={active}
            active_endpoint={endpoint}
            env={env}
            wg_port={wg_port}
            busy={busy}
            tab={tab}
            search_signal={search_signal}
            on_quick_connect={() => void quick_connect()}
            on_select={set_selection}
            on_connect={(target) => void run_connect(target)}
            on_refresh={() => void refresh()}
            on_pin={(preset) => void pin(preset)}
            on_unpin={(id) => void unpin(id)}
            latency={latency}
            fastest={fastest}
            on_measure_latency={(endpoints) => void measure(endpoints)}
          />
        </aside>
        <section class="flex min-w-0 flex-1 flex-col overflow-hidden rounded-2xl border border-white/[0.07] bg-panel shadow-[0_30px_70px_-40px_rgba(0,0,0,0.95)]">
          <StatusPanel
            tab={tab}
            snapshot={snapshot}
            target={active}
            env={env}
            settings={settings}
            country={country}
            samples={samples}
            events={events}
            busy={busy}
            on_connect={() => (active ? void run_connect(active) : void quick_connect())}
            on_disconnect={() => void run_disconnect()}
            on_enable_service={() => void service_control('install')}
            on_import={() => void pick_conf()}
            on_import_api_key={(api_key, device) => import_from_api_key(api_key, device)}
            on_save={(private_key, preshared_key, address) =>
              save_credentials(private_key, preshared_key, address)
            }
            on_zoom={(factor) => void apply_zoom(factor)}
            on_autostart={(enabled) => void toggle_autostart(enabled)}
            on_launch_prefs={(start_minimized, auto_connect) =>
              void set_launch_prefs(start_minimized, auto_connect)
            }
            on_wg_port={(port) => void apply_wg_port(port)}
            on_auto_failover={(enabled) => void toggle_auto_failover(enabled)}
            on_kill_switch={(enabled) => void toggle_kill_switch(enabled)}
            on_unlock_network={() => void unlock_network()}
            on_notify_on_failover={(enabled) => void toggle_notify_on_failover(enabled)}
            on_routing={apply_routing_config}
            on_check_updates={() => void check_updates()}
            on_install_update={() => void install_update()}
            update_info={update_info}
            checking_update={checking_update}
            installing_update={installing_update}
            on_service_control={(action) => void service_control(action)}
          />
        </section>
      </div>
    </div>
  )
}
