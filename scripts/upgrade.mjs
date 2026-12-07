#!/usr/bin/env node
// Silent in-place upgrade: build the NSIS bundle, run it with /S, relaunch the app.
import { execFileSync, execSync, spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const bundleDir = path.join(repoRoot, 'src-tauri', 'target', 'release', 'bundle', 'nsis');
const setupRe = /^Scirocco_.*x64-setup\.exe$/i;

function log(msg) {
  console.log(`[upgrade] ${msg}`);
}

function fail(msg) {
  console.error(`[upgrade] ERROR: ${msg}`);
  process.exit(1);
}

function build() {
  log('building NSIS installer: npx tauri build --bundles nsis');
  const args = ['tauri', 'build', '--bundles', 'nsis'];
  const opts = { stdio: 'inherit', cwd: repoRoot };
  try {
    execFileSync(process.platform === 'win32' ? 'npx.cmd' : 'npx', args, opts);
    return;
  } catch (err) {
    if (err && (err.code === 'ENOENT' || err.code === 'EINVAL')) {
      log('npx.cmd not spawnable directly, retrying through the shell');
      try {
        execSync('npx tauri build --bundles nsis', opts);
        return;
      } catch (err2) {
        fail(`tauri build failed: ${(err2 && err2.message) || err2}`);
      }
    }
    fail(`tauri build failed: ${(err && err.message) || err}`);
  }
}

function findInstaller() {
  let names;
  try {
    names = fs.readdirSync(bundleDir);
  } catch {
    fail(`installer directory not found: ${bundleDir}`);
  }
  const candidates = names
    .filter((name) => setupRe.test(name))
    .map((name) => {
      const full = path.join(bundleDir, name);
      return { full, mtime: fs.statSync(full).mtimeMs };
    })
    .sort((a, b) => b.mtime - a.mtime);
  if (candidates.length === 0) {
    fail(`no installer matching ${setupRe} in ${bundleDir}`);
  }
  return candidates[0].full;
}

function install(setup) {
  log('installing silently (/S)');
  const result = spawnSync(setup, ['/S'], { stdio: 'inherit' });
  if (result.error) fail(`could not run ${setup}: ${result.error.message}`);
  if (result.status !== 0) fail(`installer exited with status ${result.status}`);
}

function launch() {
  const localAppData = process.env.LOCALAPPDATA || '';
  const candidates = [
    localAppData && path.join(localAppData, 'Scirocco', 'Scirocco.exe'),
    localAppData && path.join(localAppData, 'Scirocco', 'scirocco.exe'),
    localAppData && path.join(localAppData, 'Programs', 'Scirocco', 'Scirocco.exe'),
    localAppData && path.join(localAppData, 'Programs', 'Scirocco', 'scirocco.exe'),
    'C:\\Program Files\\Scirocco\\Scirocco.exe',
    'C:\\Program Files\\Scirocco\\scirocco.exe',
  ].filter(Boolean);

  const exe = candidates.find((p) => fs.existsSync(p));
  if (!exe) {
    log('install succeeded, but no Scirocco.exe found. Looked in:');
    for (const p of candidates) log(`  ${p}`);
    return;
  }
  log(`launching ${exe}`);
  spawn(exe, [], { detached: true, stdio: 'ignore' }).unref();
}

build();
const setup = findInstaller();
log(`installer: ${setup}`);
install(setup);
launch();
log('done');
