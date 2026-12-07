export interface LoadBarProps {
  value: number
  width?: number
  title?: string
  class?: string
}

const clamp = (value: number) => (Number.isFinite(value) ? Math.min(100, Math.max(0, value)) : 0)

export const LoadBar = ({ value, width = 48, title, class: cls }: LoadBarProps) => {
  const pct = clamp(value)
  const rounded = Math.round(pct)
  const tone = pct >= 90 ? 'bg-bad' : pct >= 70 ? 'bg-warn' : 'bg-ok'
  const hint = title ?? `Server bandwidth load: ${rounded}%`

  return (
    <div
      title={hint}
      class={cls ? `flex shrink-0 items-center gap-2 ${cls}` : 'flex shrink-0 items-center gap-2'}
    >
      <div class="h-1 overflow-hidden rounded-full bg-white/[0.09]" style={{ width: `${width}px` }}>
        <div class={`h-full rounded-full ${tone}`} style={{ width: `${pct}%` }} />
      </div>
      <span class="w-8 text-right text-[11px] tabular-nums text-dim">{rounded}%</span>
    </div>
  )
}
