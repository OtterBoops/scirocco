import { useEffect, useMemo, useRef, useState } from 'preact/hooks'
import { CountryFlag } from './CountryFlag'
import { LoadBar } from './LoadBar'
import { country_of_endpoint, host_of, is_airdns, load_of_endpoint } from '../lib/lookup'
import type { Preset, Server, Selection, SidebarProps } from '../lib/types'

const SearchIcon = () => (
  <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true">
    <circle cx="7" cy="7" r="4.2" />
    <path d="M10.2 10.2l3.3 3.3" />
  </svg>
)

const ChevronIcon = () => (
  <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M6 3.5l4.5 4.5L6 12.5" />
  </svg>
)

const PinIcon = () => (
  <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M6.4 2.4h3.2l-.5 3.6 2.4 1.9v1.5H4.5V7.9l2.4-1.9-.5-3.6z" />
    <path d="M8 9.4v4.2" />
  </svg>
)

const BoltIcon = () => (
  <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M9.1 1.5L3.5 9h3.2l-.8 5.5L12.5 7H9.2l-.1-5.5z" />
  </svg>
)

const PlugIcon = () => (
  <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M6 2v3M10 2v3" />
    <path d="M4.5 5h7v2.5a3.5 3.5 0 0 1-7 0V5z" />
    <path d="M8 11v3" />
  </svg>
)

const RefreshIcon = () => (
  <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M13 8a5 5 0 1 1-1.6-3.7" />
    <path d="M13 2.6V5.4H10.2" />
  </svg>
)

const TITLES: Record<SidebarProps['tab'], string> = {
  pinned: 'Pinned',
  countries: 'Countries',
  settings: 'Settings',
}

const clamp_load = (load: number) => Math.max(0, Math.min(100, Math.round(load)))

const average_load = (servers: Server[]) =>
  servers.reduce((sum, server) => sum + server.currentload, 0) / servers.length

const country_preset = (group: { code: string; name: string; servers: Server[] }, port: number): Preset => ({
  id: group.code,
  label: group.name,
  region: `${group.servers.length} servers`,
  endpoint: `${group.code}3.vpn.airdns.org:${port}`,
})

const server_preset = (server: Server, port: number): Preset => ({
  id: server.ip_v4_in3,
  label: server.public_name,
  region: `${server.country_name} · ${server.location}`,
  endpoint: `${server.ip_v4_in3}:${port}`,
})

const file_name = (path: string | null | undefined) => {
  if (!path) return null
  const parts = path.split(/[\\/]/)
  return parts[parts.length - 1] || path
}

export const Sidebar = (props: SidebarProps) => {
  const {
    servers,
    loading,
    error,
    presets,
    selection,
    active_endpoint,
    env,
    wg_port,
    busy,
    tab,
    search_signal,
    on_quick_connect,
    on_select,
    on_connect,
    on_refresh,
    on_pin,
    on_unpin,
    latency,
    fastest,
    on_measure_latency,
  } = props

  const [query, setQuery] = useState('')
  const [open, setOpen] = useState<Record<string, boolean | undefined>>({})
  const search_ref = useRef<HTMLInputElement>(null)

  useEffect(() => {
    if (search_signal > 0) {
      search_ref.current?.focus()
      search_ref.current?.select()
    }
  }, [search_signal])

  const latency_by_host = useMemo(() => {
    const map = new Map<string, number>()
    for (const [ep, ms] of Object.entries(latency)) {
      const host = host_of(ep)
      if (host !== null && map.get(host) === undefined) map.set(host, ms)
    }
    return map
  }, [latency])

  const rtt_of = (endpoint: string) => {
    const exact = latency[endpoint]
    if (exact !== undefined) return exact
    const host = host_of(endpoint)
    return host === null ? undefined : latency_by_host.get(host)
  }

  const pinned_by = (endpoint: string) => {
    const target_host = host_of(endpoint)
    return presets.find((preset) => {
      const preset_host = host_of(preset.endpoint)
      return target_host !== null && preset_host === target_host
    })
  }

  const preset_key = presets.map((preset) => preset.endpoint).join('|')

  useEffect(() => {
    if (presets.length > 0) on_measure_latency(presets.map((preset) => preset.endpoint))
  }, [preset_key])

  const groups = useMemo(() => {
    const needle = query.trim().toLowerCase()
    const matches = (server: Server) =>
      needle.length === 0 ||
      server.country_name.toLowerCase().includes(needle) ||
      server.country_code.toLowerCase().includes(needle) ||
      server.public_name.toLowerCase().includes(needle) ||
      server.location.toLowerCase().includes(needle)

    const by_code = new Map<string, { code: string; name: string; servers: Server[] }>()
    for (const server of servers) {
      if (!matches(server)) continue
      const group = by_code.get(server.country_code)
      if (group) group.servers.push(server)
      else
        by_code.set(server.country_code, {
          code: server.country_code,
          name: server.country_name,
          servers: [server],
        })
    }

    const list = [...by_code.values()]
    for (const group of list) group.servers.sort((a, b) => a.currentload - b.currentload)
    return list.sort((a, b) => a.name.localeCompare(b.name))
  }, [servers, query])

  const countries_key = groups.map((group) => group.code).join('|')

  useEffect(() => {
    const endpoints = groups
      .map((group) => group.servers[0])
      .filter((server): server is Server => server !== undefined)
      .map((server) => server_preset(server, wg_port).endpoint)
    if (endpoints.length > 0) on_measure_latency(endpoints)
  }, [countries_key, wg_port])

  const expanded_key = groups
    .filter((group) => open[group.code] ?? query.trim().length > 0)
    .map((group) => group.code)
    .join('|')

  useEffect(() => {
    const endpoints = groups
      .filter((group) => open[group.code] ?? query.trim().length > 0)
      .flatMap((group) => group.servers.map((server) => server_preset(server, wg_port).endpoint))
    if (endpoints.length > 0) on_measure_latency(endpoints)
  }, [expanded_key, wg_port])

  const preset_selection = (preset: Preset): Selection => ({
    kind: 'preset',
    id: preset.id,
    label: preset.label,
    region: preset.region,
    endpoint: preset.endpoint,
    load: null,
  })

  const server_selection = (server: Server): Selection => ({
    kind: 'server',
    id: server.ip_v4_in3,
    label: server.public_name,
    region: `${server.country_name} · ${server.location}`,
    endpoint: `${server.ip_v4_in3}:${wg_port}`,
    load: server.currentload,
  })

  const action = (pinned: boolean) =>
    `grid h-6 w-6 shrink-0 place-items-center rounded-md transition-colors focus-visible:opacity-100 ${
      pinned ? 'text-accent hover:text-bad' : 'text-dim opacity-0 group-hover:opacity-100 hover:text-text'
    }`

  const quiet_action =
    'grid h-6 w-6 shrink-0 place-items-center rounded-md text-dim opacity-0 transition-colors hover:text-accent focus-visible:opacity-100 group-hover:opacity-100'

  const settings_rows = [
    {
      label: 'Service',
      value: env?.service_running ? 'Running' : 'Stopped',
      tone: env?.service_running ? 'text-ok' : 'text-warn',
    },
    {
      label: 'WireGuard',
      value: file_name(env?.wireguard_exe ?? env?.wg_exe) ?? 'Not found',
      tone: env?.wireguard_exe || env?.wg_exe ? 'text-text' : 'text-bad',
    },
    { label: 'Elevated', value: env?.elevated ? 'yes' : 'no', tone: 'text-text' },
    { label: 'Tunnel', value: 'scirocco', tone: 'text-text' },
  ]

  return (
    <div class="flex h-full min-h-0 flex-col">
      <div class="flex items-center gap-2 px-3.5 pb-2.5 pt-3.5">
        <span class="text-[15px] font-semibold tracking-tight text-text">{TITLES[tab]}</span>
        <span class="rounded-pill border border-white/[0.08] bg-white/[0.03] px-1.5 py-0.5 text-[10px] font-medium uppercase tracking-[0.1em] text-muted">
          AirVPN
        </span>
        <span class="ml-auto font-mono text-[11px] tabular-nums text-dim">{servers.length}</span>
      </div>

      {tab === 'countries' && (
        <div class="px-3">
          <div class="relative">
            <span class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-dim">
              <SearchIcon />
            </span>
            <input
              ref={search_ref}
              value={query}
              onInput={(event) => setQuery(event.currentTarget.value)}
              placeholder="Search servers…"
              class="w-full rounded-lg border border-white/[0.07] bg-card py-1.5 pl-7 pr-12 text-[13px] text-text placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/25"
            />
            <kbd class="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 rounded border border-white/[0.08] px-1 py-px font-mono text-[10px] text-dim">
              Ctrl+F
            </kbd>
          </div>
        </div>
      )}

      <div class="mt-2.5 min-h-0 flex-1 overflow-y-auto px-3 pb-2 [scrollbar-width:thin] [scrollbar-color:var(--color-line)_transparent]">
        {tab === 'pinned' && (
          <div class="pt-0.5">
            <button
              type="button"
              onClick={() => on_quick_connect()}
              disabled={busy || fastest === null}
              class="group flex w-full items-center gap-2.5 rounded-xl border border-white/[0.07] bg-card px-3 py-2.5 text-left transition-colors hover:border-accent/40 disabled:cursor-not-allowed disabled:opacity-50"
            >
              <span class="grid h-7 w-7 shrink-0 place-items-center rounded-lg bg-accent/12 text-accent">
                <BoltIcon />
              </span>
              <span class="min-w-0 flex-1">
                <span class="block text-[13px] font-semibold leading-tight text-text">
                  {fastest === null
                    ? 'No healthy server'
                    : fastest.rtt === null
                      ? 'Lowest load'
                      : 'Fastest server'}
                </span>
                <span class="mt-0.5 block truncate text-[11px] leading-tight tabular-nums text-dim">
                  {fastest === null
                    ? 'Refresh the server list'
                    : [
                        fastest.server.public_name,
                        fastest.server.location,
                        fastest.rtt === null ? null : `${fastest.rtt} ms`,
                        `${clamp_load(fastest.server.currentload)}%`,
                      ]
                        .filter((part) => part !== null)
                        .join(' · ')}
                </span>
              </span>
              <span class="shrink-0 text-[11px] font-semibold uppercase tracking-[0.1em] text-accent opacity-0 transition-opacity group-hover:opacity-100">
                Go
              </span>
            </button>

            <div class="mt-3.5 px-1 pb-1 text-[11px] font-semibold uppercase tracking-[0.14em] text-dim">
              Pinned
            </div>
            {presets.length === 0 && (
              <div class="px-1 py-2 text-[11px] leading-relaxed text-dim">
                No pins yet. Open Countries and hit the pin on any row.
              </div>
            )}
            <div class="space-y-0.5">
              {presets.map((preset) => {
                const target = preset_selection(preset)
                const preset_country = country_of_endpoint(preset.endpoint, servers)
                const active_country = country_of_endpoint(active_endpoint, servers)
                const preset_host = host_of(preset.endpoint)
                const active_host = host_of(active_endpoint)
                const selection_host = host_of(selection?.endpoint ?? null)
                const active =
                  (preset_host !== null &&
                    (preset_host === selection_host || preset_host === active_host)) ||
                  (is_airdns(preset.endpoint) &&
                    preset_country !== null &&
                    preset_country === active_country)
                const preset_load = load_of_endpoint(preset.endpoint, servers)
                const preset_rtt = rtt_of(preset.endpoint)
                return (
                  <div
                    key={preset.id}
                    class={`group flex items-center gap-2 rounded-lg px-2 py-1.5 transition-colors hover:bg-white/[0.04] ${
                      active ? 'bg-white/[0.05]' : ''
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => on_connect(target)}
                      class="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                    >
                      <CountryFlag code={preset_country} size={15} />
                      <span class="min-w-0 flex-1">
                        <span class="block truncate text-[13px] font-medium text-text">{preset.label}</span>
                        <span class="block truncate text-[11px] tabular-nums text-dim">
                          {preset.region}
                          {preset_load === null ? '' : ` · ${clamp_load(preset_load)}%`}
                          {preset_rtt === undefined ? '' : ` · ${preset_rtt} ms`}
                        </span>
                      </span>
                    </button>
                    <span
                      class={`h-1.5 w-1.5 shrink-0 rounded-full transition-colors ${
                        active ? 'bg-ok shadow-[0_0_8px_rgba(16,185,129,0.7)]' : 'bg-transparent'
                      }`}
                    />
                    <button
                      type="button"
                      onClick={() => on_unpin(preset.id)}
                      aria-label={`Unpin ${preset.label}`}
                      title={`Unpin ${preset.label}`}
                      class={quiet_action}
                    >
                      <PinIcon />
                    </button>
                  </div>
                )
              })}
            </div>
          </div>
        )}

        {tab === 'countries' && (
          <div>
            {groups.length === 0 && (
              <div class="px-1 py-3 text-[11px] text-dim">
                {loading ? 'Loading servers…' : 'No matches'}
              </div>
            )}
            {groups.map((group) => {
              const is_open = open[group.code] ?? query.trim().length > 0
              const group_target = country_preset(group, wg_port)
              const group_pin = pinned_by(group_target.endpoint)
              const group_rtts = group.servers
                .map((server) => rtt_of(server_preset(server, wg_port).endpoint))
                .filter((ms): ms is number => ms !== undefined)
              const group_rtt =
                group_rtts.length > 0
                  ? Math.min(...group_rtts)
                  : rtt_of(group_target.endpoint)
              return (
                <div key={group.code}>
                  <div class="group flex items-center gap-1.5 rounded-lg hover:bg-white/[0.04]">
                    <button
                      type="button"
                      onClick={() => setOpen((prev) => ({ ...prev, [group.code]: !is_open }))}
                      class="flex min-w-0 flex-1 items-center gap-2 py-1.5 pl-1 text-left"
                    >
                      <span class={`shrink-0 text-dim transition-transform ${is_open ? 'rotate-90' : ''}`}>
                        <ChevronIcon />
                      </span>
                      <CountryFlag code={group.code} size={14} />
                      <span class="min-w-0 flex-1">
                        <span class="block truncate text-[13px] font-medium leading-tight text-text">
                          {group.name}
                        </span>
                        <span class="mt-0.5 block truncate text-[11px] leading-tight tabular-nums text-dim">
                          {group.servers.length} {group.servers.length === 1 ? 'server' : 'servers'}
                          {group_rtt !== undefined ? ` · ${group_rtt} ms` : ''}
                        </span>
                      </span>
                      <LoadBar value={average_load(group.servers)} width={36} />
                    </button>
                    <button
                      type="button"
                      onClick={() => (group_pin ? on_unpin(group_pin.id) : on_pin(group_target))}
                      aria-label={`${group_pin ? 'Unpin' : 'Pin'} ${group.name}`}
                      aria-pressed={group_pin !== undefined}
                      title={`${group_pin ? 'Unpin' : 'Pin'} ${group.name}`}
                      class={action(group_pin !== undefined)}
                    >
                      <PinIcon />
                    </button>
                    <button
                      type="button"
                      onClick={() => on_connect(preset_selection(group_target))}
                      aria-label={`Connect to ${group.name}`}
                      title={`Connect to ${group.name}`}
                      class={quiet_action}
                    >
                      <PlugIcon />
                    </button>
                  </div>
                  {is_open && (
                    <div class="mb-1 space-y-px">
                      {group.servers.map((server) => {
                        const server_target = server_preset(server, wg_port)
                        const active_host = host_of(active_endpoint)
                        const active =
                          selection?.id === server.ip_v4_in3 ||
                          (active_host !== null &&
                            active_host === server.ip_v4_in3.toLowerCase())
                        const server_pin = pinned_by(server_target.endpoint)
                        const server_rtt = rtt_of(server_target.endpoint)
                        return (
                          <div
                            key={server.ip_v4_in3}
                            class={`group flex items-center gap-1.5 rounded-lg transition-colors hover:bg-white/[0.04] ${
                              active ? 'bg-white/[0.05]' : ''
                            }`}
                          >
                            <button
                              type="button"
                              onClick={() => on_select(server_selection(server))}
                              class="flex min-w-0 flex-1 items-center gap-2 py-1 pl-6 text-left"
                            >
                              <span class="min-w-0 flex-1">
                                <span class="block truncate text-[13px] text-text">{server.public_name}</span>
                                <span class="block truncate text-[11px] text-dim">
                                  {server.location}
                                  {server_rtt === undefined ? '' : ` · ${server_rtt} ms`}
                                </span>
                              </span>
                              <LoadBar value={server.currentload} width={36} />
                            </button>
                            <button
                              type="button"
                              onClick={() => (server_pin ? on_unpin(server_pin.id) : on_pin(server_target))}
                              aria-label={`${server_pin ? 'Unpin' : 'Pin'} ${server.public_name}`}
                              aria-pressed={server_pin !== undefined}
                              title={`${server_pin ? 'Unpin' : 'Pin'} ${server.public_name}`}
                              class={action(server_pin !== undefined)}
                            >
                              <PinIcon />
                            </button>
                            <button
                              type="button"
                              onClick={() => on_connect(server_selection(server))}
                              aria-label={`Connect to ${server.public_name}`}
                              title={`Connect to ${server.public_name}`}
                              class={quiet_action}
                            >
                              <PlugIcon />
                            </button>
                          </div>
                        )
                      })}
                    </div>
                  )}
                </div>
              )
            })}
          </div>
        )}

        {tab === 'settings' && (
          <div class="space-y-2 pt-0.5">
            <div class="rounded-xl border border-white/[0.07] bg-card px-3 py-2">
              {settings_rows.map((row) => (
                <div key={row.label} class="flex items-center justify-between gap-3 py-1">
                  <span class="text-[11px] text-dim">{row.label}</span>
                  <span class={`truncate font-mono text-[11px] tabular-nums ${row.tone}`}>{row.value}</span>
                </div>
              ))}
            </div>
            <p class="px-1 text-[11px] leading-relaxed text-dim">
              Template, service and zoom controls live in the Settings pane.
            </p>
          </div>
        )}
      </div>

      <div class="mt-auto flex items-center gap-2 border-t border-white/[0.06] px-3.5 py-2">
        <button
          type="button"
          onClick={on_refresh}
          class="flex items-center gap-1.5 text-[11px] text-dim transition-colors hover:text-text"
        >
          <RefreshIcon />
          {loading ? 'Loading…' : 'Refresh'}
        </button>
        <span class="ml-auto font-mono text-[11px] tabular-nums text-dim">{servers.length}</span>
      </div>
      {error !== null && (
        <div class="line-clamp-2 border-t border-bad/20 bg-bad/10 px-3 py-1.5 text-[11px] text-bad/90">
          {error}
        </div>
      )}
    </div>
  )
}
