import test from 'node:test'
import assert from 'node:assert/strict'
import {
  country_of_endpoint,
  format_bytes,
  format_rate,
  format_uptime,
  host_of,
  is_airdns,
  load_of_endpoint,
  server_for_endpoint,
} from '../src/lib/lookup.ts'
import type { Server } from '../src/lib/types.ts'

const make_server = (overrides: Partial<Server> = {}): Server => ({
  public_name: 'Ain',
  country_name: 'Switzerland',
  country_code: 'CH',
  location: 'Zurich',
  continent: 'Europe',
  users: 42,
  currentload: 25,
  health: 'ok',
  ip_v4_in3: '185.156.175.66',
  bw: 100,
  bw_max: 1000,
  ...overrides,
})

const SERVERS: Server[] = [
  make_server({
    public_name: 'Ain',
    country_code: 'CH',
    country_name: 'Switzerland',
    location: 'Zurich',
    ip_v4_in3: '185.156.175.66',
    currentload: 20,
  }),
  make_server({
    public_name: 'Biham',
    country_code: 'ch',
    country_name: 'Switzerland',
    location: 'Geneva',
    ip_v4_in3: '185.156.175.67',
    currentload: 40,
  }),
  make_server({
    public_name: 'Deneb',
    country_code: 'DE',
    country_name: 'Germany',
    location: 'Frankfurt',
    ip_v4_in3: '198.54.129.54',
    currentload: 15,
  }),
]

test('host_of extracts normalized host and handles edge cases', () => {
  assert.equal(host_of('185.156.175.66:1637'), '185.156.175.66')
  assert.equal(host_of('  CH3.VPN.AIRDNS.ORG:51820  '), 'ch3.vpn.airdns.org')
  assert.equal(host_of('nl.vpn.airdns.org'), 'nl.vpn.airdns.org')
  assert.equal(host_of(':1637'), null)
  assert.equal(host_of('   '), null)
  assert.equal(host_of(''), null)
  assert.equal(host_of(null), null)
})

test('host_of handles bracketed and bare IPv6 endpoints', () => {
  assert.equal(host_of('[2001:db8::1]:1637'), '2001:db8::1')
  assert.equal(host_of('  [2001:DB8::1]:51820  '), '2001:db8::1')
  assert.equal(host_of('[2001:db8::1]'), '2001:db8::1')
  assert.equal(host_of('2001:db8::1'), '2001:db8::1')
  assert.equal(host_of('[::1]:1637'), '::1')
  assert.equal(host_of('::1'), '::1')
  assert.equal(host_of('[]:1637'), null)
  assert.equal(host_of('[   ]'), null)
})

test('server_for_endpoint matches by IPv4 host regardless of port or case', () => {
  const hit = server_for_endpoint('185.156.175.66:47107', SERVERS)
  assert.equal(hit?.public_name, 'Ain')

  assert.equal(server_for_endpoint('1.2.3.4:1637', SERVERS), null)
  assert.equal(server_for_endpoint(null, SERVERS), null)
  assert.equal(server_for_endpoint('185.156.175.66:1637', []), null)
})

test('country_of_endpoint prefers server list then falls back to AirDNS hostname', () => {
  assert.equal(country_of_endpoint('198.54.129.54:1637', SERVERS), 'de')
  assert.equal(country_of_endpoint('ch3.vpn.airdns.org:1637', SERVERS), 'ch')
  assert.equal(country_of_endpoint('NL.vpn.airdns.org:51820', SERVERS), 'nl')
  assert.equal(country_of_endpoint('earth3.vpn.airdns.org:1637', SERVERS), null)
  assert.equal(country_of_endpoint('1.2.3.4:1637', SERVERS), null)
  assert.equal(country_of_endpoint(null, SERVERS), null)
})

test('is_airdns recognizes valid country-coded AirDNS endpoints only', () => {
  assert.equal(is_airdns('ch3.vpn.airdns.org:1637'), true)
  assert.equal(is_airdns('DE.VPN.AIRDNS.ORG:47107'), true)
  assert.equal(is_airdns('us12.vpn.airdns.org:51820'), true)
  assert.equal(is_airdns('earth3.vpn.airdns.org:1637'), false)
  assert.equal(is_airdns('ch3.vpn.airdns.org.example.com:1637'), false)
  assert.equal(is_airdns('185.156.175.66:1637'), false)
  assert.equal(is_airdns(null), false)
})

test('load_of_endpoint returns exact server load or country pool average', () => {
  assert.equal(load_of_endpoint('185.156.175.66:1637', SERVERS), 20)
  assert.equal(load_of_endpoint('ch3.vpn.airdns.org:1637', SERVERS), 30)
  assert.equal(load_of_endpoint('de3.vpn.airdns.org:51820', SERVERS), 15)
  assert.equal(load_of_endpoint('jp3.vpn.airdns.org:1637', SERVERS), null)
  assert.equal(load_of_endpoint('1.2.3.4:1637', SERVERS), null)
  assert.equal(load_of_endpoint(null, SERVERS), null)
})

test('format_bytes formats null and B/KB/MB/GB boundaries', () => {
  assert.equal(format_bytes(null), '-')
  assert.equal(format_bytes(0), '0 B')
  assert.equal(format_bytes(1023), '1023 B')
  assert.equal(format_bytes(1024), '1.0 KB')
  assert.equal(format_bytes(1536), '1.5 KB')
  assert.equal(format_bytes(1024 * 1024), '1.0 MB')
  assert.equal(format_bytes(1024 * 1024 * 1024), '1.00 GB')
  assert.equal(format_bytes(2.5 * 1024 * 1024 * 1024), '2.50 GB')
})

test('format_rate clamps invalid or non-positive rates and scales units', () => {
  assert.equal(format_rate(Number.NaN), '0 B/s')
  assert.equal(format_rate(Number.POSITIVE_INFINITY), '0 B/s')
  assert.equal(format_rate(-50), '0 B/s')
  assert.equal(format_rate(0), '0 B/s')
  assert.equal(format_rate(512.6), '513 B/s')
  assert.equal(format_rate(1024), '1.0 KB/s')
  assert.equal(format_rate(1024 * 1024), '1.00 MB/s')
  assert.equal(format_rate(2.75 * 1024 * 1024), '2.75 MB/s')
})

test('format_uptime formats hh:mm:ss and floors negative or fractional values', () => {
  assert.equal(format_uptime(-10), '00:00:00')
  assert.equal(format_uptime(0), '00:00:00')
  assert.equal(format_uptime(59.9), '00:00:59')
  assert.equal(format_uptime(65), '00:01:05')
  assert.equal(format_uptime(3661), '01:01:01')
  assert.equal(format_uptime(100 * 3600 + 2 * 60 + 3), '100:02:03')
})
