import { invoke } from '@tauri-apps/api/core'
import type { EnvInfo, Preset, Server, Settings, TunnelEvent, TunnelSnapshot, UpdateInfo } from './types'

export const fetchServers = () => invoke<Server[]>('fetch_servers')
export const loadSettings = () => invoke<Settings>('get_settings')
export const importWgConf = (path: string) => invoke<Settings>('import_wg_conf', { path })
export const importFromApiKey = (api_key: string, device: string | null) =>
  invoke<Settings>('import_from_api_key', { apiKey: api_key, device })
export const saveWgCredentials = (
  private_key: string | null,
  preshared_key: string | null,
  address: string,
) => invoke<Settings>('save_wg_credentials', { privateKey: private_key, presharedKey: preshared_key, address })
export const loadEnv = () => invoke<EnvInfo>('get_env')
export const snapshot = () => invoke<TunnelSnapshot>('get_snapshot')
export const connect = (endpoint: string, label: string, region: string) =>
  invoke<TunnelSnapshot>('connect', { endpoint, label, region })
export const disconnect = () => invoke<TunnelSnapshot>('disconnect')
export const addPreset = (preset: Preset) => invoke<Settings>('add_preset', { preset })
export const removePreset = (id: string) => invoke<Settings>('remove_preset', { id })
export const quitApp = () => invoke<void>('quit_app')
export const setZoom = (factor: number) => invoke<number>('set_zoom', { factor })
export const setAutostart = (enabled: boolean) => invoke<boolean>('set_autostart', { enabled })
export const setLaunchPrefs = (start_minimized: boolean, auto_connect: boolean) =>
  invoke<Settings>('set_launch_prefs', { startMinimized: start_minimized, autoConnect: auto_connect })
export const setWgPort = (port: number) => invoke<Settings>('set_wg_port', { port })
export const setAutoFailover = (enabled: boolean) =>
  invoke<Settings>('set_auto_failover', { enabled })
export const setKillSwitch = (enabled: boolean) =>
  invoke<Settings>('set_kill_switch', { enabled })
export const setAllowLan = (enabled: boolean) => invoke<Settings>('set_allow_lan', { enabled })
export const unlockNetwork = () => invoke<TunnelSnapshot>('unlock_network')
export const setNotifyOnFailover = (enabled: boolean) =>
  invoke<Settings>('set_notify_on_failover', { enabled })
export const getEvents = () => invoke<TunnelEvent[]>('get_events')
export const setRoutingConfig = (
  allow_lan: boolean,
  excluded_cidrs: string[],
  dns_override: string | null,
  mtu_override: number | null,
) =>
  invoke<Settings>('set_routing_config', {
    allowLan: allow_lan,
    excludedCidrs: excluded_cidrs,
    dnsOverride: dns_override,
    mtuOverride: mtu_override,
  })
export const checkUpdates = () => invoke<UpdateInfo>('check_updates')
export const installUpdate = () => invoke<void>('install_update')
export const controlService = (action: 'install' | 'start' | 'stop' | 'restart' | 'uninstall') =>
  invoke<EnvInfo>('control_service', { action })
export const measureLatency = (endpoints: string[]) =>
  invoke<Record<string, number>>('measure_latency', { endpoints })
