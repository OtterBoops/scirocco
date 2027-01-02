import type { Server } from './types'

export const host_of = (endpoint: string | null) => {
  if (!endpoint) return null
  const trimmed = endpoint.trim()
  if (!trimmed) return null

  let raw: string
  if (trimmed.startsWith('[')) {
    const close = trimmed.indexOf(']')
    raw = close > 0 ? trimmed.slice(1, close) : trimmed
  } else {
    const first = trimmed.indexOf(':')
    const last = trimmed.lastIndexOf(':')
    raw = first >= 0 && first === last ? trimmed.slice(0, last) : trimmed
  }

  const host = raw.trim().toLowerCase()
  return host.length > 0 ? host : null
}

const airdns_code = (host: string) => {
  const match = /^([a-z]{2})\d*\.vpn\.airdns\.org$/.exec(host)
  return match ? match[1] : null
}

export const server_for_endpoint = (endpoint: string | null, servers: Server[]) => {
  const host = host_of(endpoint)
  if (!host) return null
  return servers.find((server) => server.ip_v4_in3.toLowerCase() === host) ?? null
}

export const country_of_endpoint = (endpoint: string | null, servers: Server[]): string | null => {
  const host = host_of(endpoint)
  if (!host) return null
  const server = server_for_endpoint(endpoint, servers)
  if (server) return server.country_code.toLowerCase()
  const code = airdns_code(host)
  return code ? code.toLowerCase() : null
}

export const is_airdns = (endpoint: string | null): boolean => {
  const host = host_of(endpoint)
  return host !== null && airdns_code(host) !== null
}

export const load_of_endpoint = (endpoint: string | null, servers: Server[]): number | null => {
  const server = server_for_endpoint(endpoint, servers)
  if (server) return server.currentload
  const code = country_of_endpoint(endpoint, servers)
  if (!code) return null
  const pool = servers.filter((entry) => entry.country_code.toLowerCase() === code)
  if (pool.length === 0) return null
  return pool.reduce((sum, entry) => sum + entry.currentload, 0) / pool.length
}

export const format_bytes = (bytes: number | null): string => {
  if (bytes === null) return '-'
  if (bytes < 1024) return `${bytes} B`
  const kb = bytes / 1024
  if (kb < 1024) return `${kb.toFixed(1)} KB`
  const mb = kb / 1024
  if (mb < 1024) return `${mb.toFixed(1)} MB`
  return `${(mb / 1024).toFixed(2)} GB`
}

export const format_rate = (bytes_per_second: number): string => {
  if (!Number.isFinite(bytes_per_second) || bytes_per_second <= 0) return '0 B/s'
  if (bytes_per_second < 1024) return `${Math.round(bytes_per_second)} B/s`
  const kb = bytes_per_second / 1024
  if (kb < 1024) return `${kb.toFixed(1)} KB/s`
  return `${(kb / 1024).toFixed(2)} MB/s`
}

export const format_uptime = (seconds: number): string => {
  const total = Math.max(0, Math.floor(seconds))
  const h = String(Math.floor(total / 3600)).padStart(2, '0')
  const m = String(Math.floor((total % 3600) / 60)).padStart(2, '0')
  const s = String(total % 60).padStart(2, '0')
  return `${h}:${m}:${s}`
}
