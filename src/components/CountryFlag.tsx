import { type FlagSpec, flag_code, flag_for } from '../lib/flags'

export interface CountryFlagProps {
  code: string | null | undefined
  size?: number
  class?: string
}

const FRAME = 'block shrink-0 overflow-hidden rounded-[2px] ring-1 ring-white/10'

const cross_bars = (fill: string, width: number) => (
  <>
    <rect x={18 - width / 2} y="0" width={width} height="45" fill={fill} />
    <rect x="0" y={22.5 - width / 2} width="60" height={width} fill={fill} />
  </>
)

const Cross = ({ spec }: { spec: Extract<FlagSpec, { kind: 'cross' }> }) => {
  const rim = spec.colors[1]
  return (
    <>
      <rect width="60" height="45" fill={spec.colors[0]} />
      {rim ? cross_bars(rim, 15) : null}
      {cross_bars(spec.cross, rim ? 9 : 12)}
    </>
  )
}

export const CountryFlag = ({ code, size = 15, class: cls }: CountryFlagProps) => {
  const spec = flag_for(code)
  const width = (size * 4) / 3
  const frame = cls ? `${FRAME} ${cls}` : FRAME

  if (!spec) {
    return (
      <svg width={width} height={size} viewBox="0 0 60 45" class={`${frame} text-muted`} aria-hidden="true">
        <rect width="60" height="45" fill="#fff" fill-opacity="0.06" />
        <text x="30" y="23.5" text-anchor="middle" dominant-baseline="central" font-size="21" font-weight="700" fill="currentColor">
          {flag_code(code)}
        </text>
      </svg>
    )
  }

  return (
    <svg width={width} height={size} viewBox={spec.kind === 'svg' ? spec.viewBox : '0 0 60 45'} class={frame} aria-hidden="true">
      {spec.kind === 'svg' ? <g dangerouslySetInnerHTML={{ __html: spec.body }} /> : null}
      {spec.kind === 'cross' ? <Cross spec={spec} /> : null}
      {spec.kind === 'bands'
        ? spec.colors.map((fill, index) =>
            spec.dir === 'h' ? (
              <rect key={index} x="0" y={(45 / spec.colors.length) * index} width="60" height={45 / spec.colors.length} fill={fill} />
            ) : (
              <rect key={index} x={(60 / spec.colors.length) * index} y="0" width={60 / spec.colors.length} height="45" fill={fill} />
            ),
          )
        : null}
    </svg>
  )
}
