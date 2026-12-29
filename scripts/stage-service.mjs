import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = dirname(fileURLToPath(new URL('.', import.meta.url)))
const manifest = join(root, 'src-tauri', 'Cargo.toml')
const SIDECARS = ['scirocco-service', 'scirocco-cli']

execFileSync(
  'cargo',
  [
    'build',
    '--release',
    '--features',
    'tauri/custom-protocol',
    '--manifest-path',
    manifest,
    ...SIDECARS.flatMap((name) => ['--bin', name]),
  ],
  { stdio: 'inherit' },
)

const verbose = execFileSync('rustc', ['-vV'], { encoding: 'utf8' })
const host = verbose.split('\n').find((line) => line.startsWith('host: '))?.slice(6).trim()
if (!host) throw new Error('could not read the host triple from rustc -vV')

const ext = process.platform === 'win32' ? '.exe' : ''
mkdirSync(join(root, 'src-tauri', 'binaries'), { recursive: true })

for (const name of SIDECARS) {
  const from = join(root, 'src-tauri', 'target', 'release', `${name}${ext}`)
  if (!existsSync(from)) throw new Error(`build produced no ${name} at ${from}`)
  const to = join(root, 'src-tauri', 'binaries', `${name}-${host}${ext}`)
  copyFileSync(from, to)
  console.log(`staged ${to}`)
}
