import { BrandMark } from './Brand'
import type { Tab } from '../lib/types'

const PinIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M12 17v5" />
    <path d="M9 3h6l-1 6 3.5 2.5V14h-11v-2.5L10 9 9 3z" />
  </svg>
)

const GlobeIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <circle cx="12" cy="12" r="9" />
    <path d="M3 12h18" />
    <path d="M12 3a15 15 0 0 1 0 18a15 15 0 0 1 0-18z" />
  </svg>
)

const SlidersIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M4 7h10" />
    <path d="M18 7h2" />
    <path d="M4 17h4" />
    <path d="M12 17h8" />
    <circle cx="16" cy="7" r="2" />
    <circle cx="10" cy="17" r="2" />
  </svg>
)

const PowerIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M12 3v9" />
    <path d="M6.5 6.5a8 8 0 1 0 11 0" />
  </svg>
)

const SidebarToggleIcon = ({ open }: { open: boolean }) => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <rect x="3" y="4" width="18" height="16" rx="2" />
    <path d="M9 4v16" />
    {open ? <path d="M15 9l-3 3 3 3" /> : <path d="M13 9l3 3-3 3" />}
  </svg>
)

const ITEMS: { id: Tab; label: string; hint: string; icon: () => preact.JSX.Element }[] = [
  { id: 'pinned', label: 'Pinned', hint: 'Ctrl+1', icon: PinIcon },
  { id: 'countries', label: 'Countries', hint: 'Ctrl+2', icon: GlobeIcon },
  { id: 'settings', label: 'Settings', hint: 'Ctrl+3', icon: SlidersIcon },
]

export interface RailProps {
  tab: Tab
  expanded: boolean
  on_tab: (tab: Tab) => void
  on_toggle_expand: () => void
  on_quit: () => void
}

export const Rail = ({ tab, expanded, on_tab, on_toggle_expand, on_quit }: RailProps) => (
  <nav
    class={`flex shrink-0 flex-col rounded-2xl border border-white/[0.07] bg-panel py-3 transition-all duration-200 ${
      expanded ? 'w-[168px] px-2.5' : 'w-[58px] items-center'
    }`}
  >
    <div class={`flex items-center ${expanded ? 'gap-2.5 px-1.5' : 'justify-center'}`}>
      <BrandMark size={28} />
      {expanded && (
        <span class="whitespace-nowrap text-[15px] font-semibold tracking-tight text-text">
          Scirocco
        </span>
      )}
    </div>

    <div class={`mt-5 flex flex-col gap-1.5 ${expanded ? 'w-full' : 'items-center'}`}>
      {ITEMS.map((item) => {
        const active = tab === item.id
        const Icon = item.icon
        return (
          <button
            key={item.id}
            type="button"
            onClick={() => on_tab(item.id)}
            title={`${item.label} (${item.hint})`}
            aria-label={item.label}
            aria-pressed={active}
            class={`flex h-10 items-center rounded-xl transition-colors ${
              expanded ? 'w-full gap-2.5 px-2.5 text-[13px] font-medium' : 'w-10 justify-center'
            } ${
              active
                ? 'bg-accent text-[#06222e] shadow-[0_6px_18px_-8px_rgba(56,189,248,0.9)]'
                : 'text-dim hover:bg-white/[0.05] hover:text-text'
            }`}
          >
            <span class="shrink-0">
              <Icon />
            </span>
            {expanded && <span class="whitespace-nowrap">{item.label}</span>}
          </button>
        )
      })}
    </div>

    <div class={`mt-auto flex flex-col gap-1.5 ${expanded ? 'w-full' : 'items-center'}`}>
      <button
        type="button"
        onClick={on_toggle_expand}
        title={expanded ? 'Collapse navigation (Ctrl+B)' : 'Expand navigation (Ctrl+B)'}
        aria-label={expanded ? 'Collapse navigation' : 'Expand navigation'}
        aria-expanded={expanded}
        class={`flex h-10 items-center rounded-xl text-dim transition-colors hover:bg-white/[0.05] hover:text-text ${
          expanded ? 'w-full gap-2.5 px-2.5 text-[13px] font-medium' : 'w-10 justify-center'
        }`}
      >
        <span class="shrink-0">
          <SidebarToggleIcon open={expanded} />
        </span>
        {expanded && <span class="whitespace-nowrap">Collapse</span>}
      </button>
      <button
        type="button"
        onClick={on_quit}
        title="Quit Scirocco"
        aria-label="Quit Scirocco"
        class={`flex h-10 items-center rounded-xl text-dim transition-colors hover:bg-bad/15 hover:text-bad ${
          expanded ? 'w-full gap-2.5 px-2.5 text-[13px] font-medium' : 'w-10 justify-center'
        }`}
      >
        <span class="shrink-0">
          <PowerIcon />
        </span>
        {expanded && <span class="whitespace-nowrap">Quit</span>}
      </button>
    </div>
  </nav>
)
