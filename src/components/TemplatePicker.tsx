import { useState } from 'preact/hooks'
import type { TemplatePickerProps } from '../lib/types'

const file_name = (path: string | null | undefined) => {
  if (!path) return null
  const parts = path.split(/[\\/]/)
  return parts[parts.length - 1] || path
}

export const TemplatePicker = ({ settings, busy, on_pick, on_apply }: TemplatePickerProps) => {
  const [path, set_path] = useState(settings?.template_path ?? '')

  const apply = () => {
    const next = path.trim()
    if (next) on_apply(next)
  }

  return (
    <section class="rounded-2xl border border-white/[0.07] bg-card p-5">
      <div class="flex items-center justify-between gap-3">
        <div class="text-[15px] font-semibold text-text">WireGuard template</div>
        <span class="flex items-center gap-1.5">
          <span class={`h-1.5 w-1.5 rounded-full ${settings?.template_exists ? 'bg-ok' : 'bg-warn'}`} />
          <span class={`text-[11px] ${settings?.template_exists ? 'text-dim' : 'text-warn'}`}>
            {settings?.template_exists ? 'loaded' : 'missing'}
          </span>
        </span>
      </div>

      <div class="mt-3 flex items-center gap-2">
        <div class="flex min-w-0 flex-1 items-center gap-2 rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2">
          <span class="min-w-0 truncate font-mono text-[11px] text-muted">
            {file_name(settings?.template_path) ?? 'no file selected'}
          </span>
        </div>
        <button
          type="button"
          onClick={on_pick}
          disabled={busy}
          class="shrink-0 rounded-lg border border-white/[0.09] bg-white/[0.04] px-3 py-2 text-[13px] font-medium text-text transition-colors hover:bg-white/[0.08] disabled:opacity-50"
        >
          Browse
        </button>
      </div>

      <div class="mt-2 flex items-center gap-2">
        <input
          type="text"
          value={path}
          placeholder="Paste a path to an AirVPN .conf"
          onInput={(event) => set_path(event.currentTarget.value)}
          class="min-w-0 flex-1 rounded-lg border border-white/[0.07] bg-ink/60 px-3 py-2 font-mono text-[11px] text-muted placeholder:text-dim focus:border-accent/50 focus:outline-none focus:ring-2 focus:ring-accent/20"
        />
        <button
          type="button"
          onClick={apply}
          disabled={busy || !path.trim()}
          class="shrink-0 rounded-lg px-3 py-2 text-[13px] font-medium text-accent transition-colors hover:text-accent-soft disabled:cursor-not-allowed disabled:opacity-40"
        >
          Use path
        </button>
      </div>

      <p class="mt-3 text-[11px] leading-relaxed text-dim">
        Keys stay local. Only the Endpoint line is rewritten per server.
      </p>
    </section>
  )
}
