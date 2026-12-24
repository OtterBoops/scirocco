import { useId } from 'preact/hooks'

const SHIELD = 'M512 158 L806 262 V520 C806 700 676 812 512 872 C348 812 218 700 218 520 V262 Z'
const WAVE_ONE = 'M310 570 C380 534 446 602 516 566 C586 530 652 598 704 562'
const WAVE_TWO = 'M310 664 C380 628 446 696 516 660 C586 624 652 692 704 656'
const STAR = 'M688 266 L704 316 L754 332 L704 348 L688 398 L672 348 L622 332 L672 316 Z'

export const BrandMark = ({ size = 28, class: cls }: { size?: number; class?: string }) => {
  const gradient_id = useId()
  return (
    <svg width={size} height={size} viewBox="0 0 1024 1024" class={cls} aria-hidden="true" focusable="false">
      <defs>
        <linearGradient id={gradient_id} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stop-color="#38bdf8" />
          <stop offset="1" stop-color="#10b981" />
        </linearGradient>
      </defs>
      <rect width="1024" height="1024" rx="232" fill="#131922" />
      <path d={SHIELD} fill={`url(#${gradient_id})`} />
      <path d={WAVE_ONE} fill="none" stroke="#131922" stroke-width="42" stroke-linecap="round" />
      <path d={WAVE_TWO} fill="none" stroke="#131922" stroke-width="42" stroke-linecap="round" />
      <path d={STAR} fill="#f1f5f9" />
    </svg>
  )
}
