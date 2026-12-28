import { useEffect, useState } from 'preact/hooks'
import type { TemplatePickerProps } from '../lib/types'

export const TemplatePicker = ({
  settings,
  busy,
  on_import,
  on_import_api_key,
  on_save,
}: TemplatePickerProps) => {
  const [private_key, set_private_key] = useState('')
  const [preshared_key, set_preshared_key] = useState('')
  const [clear_psk, set_clear_psk] = useState(false)
  const [address, set_address] = useState(settings?.address ?? '')
  const [show_api_key, set_show_api_key] = useState(false)
  const [api_key, set_api_key] = useState('')
  const [device, set_device] = useState('')

  useEffect(() => {
    set_address(settings?.address ?? '')
  }, [settings?.address])

  useEffect(() => {
    if (!settings?.has_preshared_key) set_clear_psk(false)
  }, [settings?.has_preshared_key])

  const ready = settings?.profile_ready === true

  const save = async () => {
    const psk = clear_psk ? '' : preshared_key.trim().length > 0 ? preshared_key.trim() : null
    const ok = await on_save(private_key.trim(), psk, address.trim())
    if (ok) {
      set_private_key('')
      set_preshared_key('')
      set_clear_psk(false)
    }
  }

  const fetch_api_key = async () => {
    const ok = await on_import_api_key(api_key.trim(), device.trim().length > 0 ? device.trim() : null)
    if (ok) {
      set_api_key('')
      set_device('')
      set_show_api_key(false)
    }
  }

  const can_save = address.trim().length > 0 && (private_key.trim().length > 0 || settings?.has_private_key === true)

  return (
    <section class="rounded-2xl border border-white/[0.07] bg-card p-5">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <span class="text-[15px] font-semibold text-text">AirVPN credentials</span>
          <span
            class={`whitespace-nowrap rounded-pill px-1.5 py-0.5 text-[10px] font-medium uppercase tracking-[0.1em] ${
              ready ? 'bg-ok/15 text-ok' : 'bg-warn/15 text-warn'
            }`}
          >
            {ready ? 'ready' : 'not configured'}
          </span>
        </div>
        <div class="flex items-center gap-2">
          <button
            type="button"
            onClick={() => set_show_api_key((prev) => !prev)}
            disabled={busy}
            class="shrink-0 rounded-lg border border-white/[0.09] bg-white/[0.02] px-3 py-1.5 text-[11px] font-medium text-muted transition-colors hover:bg-white/[0.06] hover:text-text disabled:opacity-50"
          >
            {show_api_key ? 'Hide API key' : 'Use API key'}
          </button>
          <button
            type="button"
            onClick={on_import}
            disabled={busy}
            class="shrink-0 rounded-lg border border-white/[0.09] bg-white/[0.04] px-3 py-1.5 text-[11px] font-medium text-text transition-colors hover:bg-white/[0.08] disabled:opacity-50"
          >
            Import .conf
          </button>
        </div>
      </div>

      {show_api_key && (
        <div class="mt-3 rounded-xl border border-white/[0.07] bg-ink/40 p-3.5">
          <div class="grid grid-cols-1 gap-2.5 md:grid-cols-2">
            <label class="block">
              <span class="mb-1 block text-[11px] text-dim">AirVPN API key</span>
              <input
                type="password"
                value={api_key}
                autocomplete="off"
                spellcheck={false}
                placeholder="From airvpn.org/apisettings"
                onInput={(event) => set_api_key(event.currentTarget.value)}
                class="w-full rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2 font-mono text-[11px] text-muted placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/20"
              />
            </label>
            <label class="block">
              <span class="mb-1 block text-[11px] text-dim">Device (optional)</span>
              <input
                type="text"
                value={device}
                autocomplete="off"
                spellcheck={false}
                placeholder="Default device"
                onInput={(event) => set_device(event.currentTarget.value)}
                class="w-full rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2 font-mono text-[11px] text-muted placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/20"
              />
            </label>
          </div>
          <div class="mt-2.5 flex items-center justify-between gap-3">
            <p class="text-[11px] leading-relaxed text-dim">
              Fetches your WireGuard keys once via AirVPN's generator API. The API key is never saved.
            </p>
            <button
              type="button"
              onClick={() => void fetch_api_key()}
              disabled={busy || api_key.trim().length === 0}
              class="shrink-0 rounded-lg bg-accent px-3 py-1.5 text-[11px] font-semibold text-[#06222e] transition-colors hover:bg-accent-soft disabled:cursor-not-allowed disabled:opacity-40"
            >
              Fetch keys
            </button>
          </div>
        </div>
      )}

      <div class="mt-4 space-y-2.5">
        <label class="block">
          <span class="mb-1 block text-[11px] text-dim">Private key</span>
          <input
            type="password"
            value={private_key}
            autocomplete="off"
            spellcheck={false}
            placeholder={settings?.has_private_key ? 'Saved (paste to replace)' : 'Paste PrivateKey'}
            onInput={(event) => set_private_key(event.currentTarget.value)}
            class="w-full rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2 font-mono text-[11px] text-muted placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/20"
          />
        </label>

        <label class="block">
          <span class="mb-1 flex items-center justify-between text-[11px] text-dim">
            <span>Preshared key</span>
            {settings?.has_preshared_key && (
              <button
                type="button"
                onClick={() => {
                  set_clear_psk((prev) => !prev)
                  set_preshared_key('')
                }}
                class="text-[10px] font-medium text-muted transition-colors hover:text-bad"
              >
                {clear_psk ? 'Keep existing' : 'Clear'}
              </button>
            )}
          </span>
          <input
            type="password"
            value={preshared_key}
            autocomplete="off"
            spellcheck={false}
            placeholder={
              clear_psk
                ? 'Will be removed on save'
                : settings?.has_preshared_key
                  ? 'Saved (paste to replace)'
                  : 'Optional PresharedKey'
            }
            onInput={(event) => {
              set_clear_psk(false)
              set_preshared_key(event.currentTarget.value)
            }}
            class="w-full rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2 font-mono text-[11px] text-muted placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/20"
          />
        </label>

        <label class="block">
          <span class="mb-1 block text-[11px] text-dim">Assigned address</span>
          <input
            type="text"
            value={address}
            spellcheck={false}
            placeholder="10.128.0.2/32, fd7d:76ee:e68f:a993::2/128"
            onInput={(event) => set_address(event.currentTarget.value)}
            class="w-full rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2 font-mono text-[11px] text-muted placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/20"
          />
        </label>
      </div>

      <div class="mt-3 flex items-center justify-between gap-3">
        <p class="text-[11px] leading-relaxed text-dim">
          Stored in Scirocco's config. Nothing is read from Downloads after import.
        </p>
        <button
          type="button"
          onClick={() => void save()}
          disabled={busy || !can_save}
          class="shrink-0 rounded-lg bg-accent px-4 py-1.5 text-[13px] font-semibold text-[#06222e] transition-colors hover:bg-accent-soft disabled:cursor-not-allowed disabled:opacity-40"
        >
          Save
        </button>
      </div>
    </section>
  )
}
