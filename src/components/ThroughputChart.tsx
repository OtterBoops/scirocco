import { useMemo } from 'preact/hooks'

export interface ThroughputSample {
  down: number
  up: number
}

export interface ThroughputChartProps {
  samples: ThroughputSample[]
  height?: number | string
  class?: string
}

const VIEW_W = 300
const DOWN = '#38bdf8'
const UP = '#10b981'
const GRID = [0.25, 0.5, 0.75]

let chartSeq = 0

const finite = (v: number): number => (Number.isFinite(v) && v > 0 ? v : 0)

const points = (values: number[], yMax: number, h: number): string => {
  const step = VIEW_W / (values.length - 1)
  return values.map((v, i) => `${(i * step).toFixed(2)},${(h - (v / yMax) * h).toFixed(2)}`).join(' L')
}

const areaPath = (values: number[], yMax: number, h: number): string =>
  `M0,${h} L${points(values, yMax, h)} L${VIEW_W},${h} Z`

const linePath = (values: number[], yMax: number, h: number): string => `M${points(values, yMax, h)}`

export const ThroughputChart = ({ samples, height = 116, class: className }: ThroughputChartProps) => {
  const box = typeof height === 'number' ? height : 132
  const gid = useMemo(() => `tc-${++chartSeq}`, [])
  const down = samples.map((s) => finite(s.down))
  const up = samples.map((s) => finite(s.up))
  const yMax = Math.max(1024, ...down, ...up) * 1.15
  const charted = samples.length >= 2
  const baseline = box - 0.75

  const series = [
    { key: 'down', colour: DOWN, values: down },
    { key: 'up', colour: UP, values: up },
  ]

  return (
    <svg
      viewBox={`0 0 ${VIEW_W} ${box}`}
      preserveAspectRatio="none"
      class={className ? `w-full block ${className}` : 'w-full block'}
      style={{ height }}
      aria-hidden="true"
    >
      <defs>
        {series.map((s) => (
          <linearGradient
            key={s.key}
            id={`${gid}-${s.key}`}
            x1="0"
            y1="0"
            x2="0"
            y2={box}
            gradientUnits="userSpaceOnUse"
          >
            <stop offset="0%" stop-color={s.colour} stop-opacity="0.28" />
            <stop offset="100%" stop-color={s.colour} stop-opacity="0" />
          </linearGradient>
        ))}
      </defs>
      {GRID.map((f) => (
        <line
          key={f}
          x1="0"
          x2={VIEW_W}
          y1={box * f}
          y2={box * f}
          stroke-width="1"
          vector-effect="non-scaling-stroke"
          class="stroke-white/[0.05]"
        />
      ))}
      {charted ? (
        series.map((s) => (
          <g key={s.key}>
            <path d={areaPath(s.values, yMax, box)} fill={`url(#${gid}-${s.key})`} />
            <path
              d={linePath(s.values, yMax, box)}
              fill="none"
              stroke={s.colour}
              stroke-width="1.5"
              stroke-linejoin="round"
              vector-effect="non-scaling-stroke"
            />
          </g>
        ))
      ) : (
        <line
          x1="0"
          x2={VIEW_W}
          y1={baseline}
          y2={baseline}
          stroke-width="1"
          vector-effect="non-scaling-stroke"
          class="stroke-white/[0.12]"
        />
      )}
    </svg>
  )
}
