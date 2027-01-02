import type { ThroughputSample } from '../components/ThroughputChart'

export interface Server {
  public_name: string
  country_name: string
  country_code: string
  location: string
  continent: string
  users: number
  currentload: number
  health: string
  ip_v4_in3: string
  bw: number
  bw_max: number
}

export interface Preset {
  id: string
  label: string
  region: string
  endpoint: string
}

export interface Target {
  endpoint: string
  label: string
  region: string
}

export interface Settings {
  tunnel_name: string
  presets: Preset[]
  zoom: number
  last_target: Target | null
  start_minimized: boolean
  auto_connect: boolean
  autostart: boolean
  wg_port: number
  auto_failover: boolean
  kill_switch: boolean
  allow_lan: boolean
  notify_on_failover: boolean
  excluded_cidrs: string[]
  dns_override: string | null
  mtu_override: number | null
  has_private_key: boolean
  has_preshared_key: boolean
  address: string
  profile_ready: boolean
}

export interface FastestPick {
  server: Server
  rtt: number | null
}

export interface UpdateInfo {
  available: boolean
  version: string | null
  notes: string | null
  error: string | null
}

export interface EnvInfo {
  wireguard_exe: string | null
  wg_exe: string | null
  elevated: boolean
  service_running: boolean
  default_template: string
}

export type TunnelState = 'disconnected' | 'connecting' | 'connected' | 'disconnecting' | 'error'

export type TunnelEventKind = 'connect' | 'disconnect' | 'failover' | 'drop' | 'error'

export interface TunnelEvent {
  ts: number
  kind: TunnelEventKind
  message: string
}

export type Tab = 'pinned' | 'countries' | 'settings'

export interface TunnelSnapshot {
  state: TunnelState
  endpoint: string | null
  server_label: string | null
  location: string | null
  public_ip: string | null
  handshake_age_secs: number | null
  rx_bytes: number | null
  tx_bytes: number | null
  error: string | null
  kill_switch_active: boolean
}

export interface Selection {
  kind: 'preset' | 'server'
  id: string
  label: string
  region: string
  endpoint: string
  load: number | null
}

export interface SidebarProps {
  servers: Server[]
  loading: boolean
  error: string | null
  presets: Preset[]
  selection: Selection | null
  active_endpoint: string | null
  env: EnvInfo | null
  wg_port: number
  busy: boolean
  tab: Tab
  search_signal: number
  on_quick_connect: () => void
  on_select: (selection: Selection) => void
  on_connect: (selection: Selection) => void
  on_refresh: () => void
  on_pin: (preset: Preset) => void
  on_unpin: (id: string) => void
  latency: Record<string, number>
  fastest: FastestPick | null
  on_measure_latency: (endpoints: string[]) => void
}

export interface StatusPanelProps {
  tab: Tab
  snapshot: TunnelSnapshot
  target: Selection | null
  env: EnvInfo | null
  settings: Settings | null
  country: string | null
  samples: ThroughputSample[]
  events: TunnelEvent[]
  busy: boolean
  on_connect: () => void
  on_disconnect: () => void
  on_enable_service: () => void
  on_import: () => void
  on_import_api_key: (api_key: string, device: string | null) => Promise<boolean>
  on_save: (private_key: string, preshared_key: string | null, address: string) => Promise<boolean>
  on_zoom: (factor: number) => void
  on_autostart: (enabled: boolean) => void
  on_launch_prefs: (start_minimized: boolean, auto_connect: boolean) => void
  on_wg_port: (port: number) => void
  on_auto_failover: (enabled: boolean) => void
  on_kill_switch: (enabled: boolean) => void
  on_unlock_network: () => void
  on_notify_on_failover: (enabled: boolean) => void
  on_routing: (
    allow_lan: boolean,
    excluded_cidrs: string[],
    dns_override: string | null,
    mtu_override: number | null,
  ) => Promise<string | null>
  on_check_updates: () => void
  on_install_update: () => void
  update_info: UpdateInfo | null
  checking_update: boolean
  installing_update: boolean
  on_service_control: (action: 'install' | 'start' | 'stop' | 'restart' | 'uninstall') => void
}

export interface TemplatePickerProps {
  settings: Settings | null
  busy: boolean
  on_import: () => void
  on_import_api_key: (api_key: string, device: string | null) => Promise<boolean>
  on_save: (private_key: string, preshared_key: string | null, address: string) => Promise<boolean>
}
