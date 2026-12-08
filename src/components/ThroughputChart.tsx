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

// Two light neighbor-blend passes turn spiky 2s bursts into gentle rolling waves.
const smooth = (values: number[]): number[] => {
  if (values.length < 3) return values
  const pass = (src: number[]) =>
    src.map((v, i) => {
      const prev = src[i - 1] ?? v
      const next = src[i + 1] ?? v
      return prev * 0.25 + v * 0.5 + next * 0.25
    })
  return pass(pass(values))
}

interface Pt {
  x: number
  y: number
}

const toCoords = (values: number[], yMax: number, h: number): Pt[] => {
  const step = VIEW_W / (values.length - 1)
  return values.map((v, i) => ({
    x: i * step,
    y: Math.max(1, Math.min(h - 0.75, h - (v / yMax) * (h - 4))),
  }))
}

// Monotone cubic Hermite spline (Fritsch-Carlson) so curves stay wavey without undershooting 0.
const wavePath = (pts: Pt[]): string => {
  const n = pts.length
  if (n === 0) return ''
  if (n === 1) return `M${pts[0].x.toFixed(2)},${pts[0].y.toFixed(2)}`

  const dx: number[] = []
  const m: number[] = []
  for (let i = 0; i < n - 1; i++) {
    const d = pts[i + 1].x - pts[i].x
    dx.push(d)
    m.push(d === 0 ? 0 : (pts[i + 1].y - pts[i].y) / d)
  }

  const t: number[] = new Array(n).fill(0)
  t[0] = m[0]
  t[n - 1] = m[n - 2]
  for (let i = 1; i < n - 1; i++) {
    t[i] = m[i - 1] * m[i] <= 0 ? 0 : (m[i - 1] + m[i]) * 0.5
  }

  for (let i = 0; i < n - 1; i++) {
    if (m[i] === 0) {
      t[i] = 0
      t[i + 1] = 0
    } else {
      const a = t[i] / m[i]
      const b = t[i + 1] / m[i]
      const norm = Math.hypot(a, b)
      if (norm > 3) {
        const s = 3 / norm
        t[i] = s * a * m[i]
        t[i + 1] = s * b * m[i]
      }
    }
  }

  let d = `M${pts[0].x.toFixed(2)},${pts[0].y.toFixed(2)}`
  for (let i = 0; i < n - 1; i++) {
    const h = dx[i]
    const cp1x = pts[i].x + h / 3
    const cp1y = pts[i].y + (t[i] * h) / 3
    const cp2x = pts[i + 1].x - h / 3
    const cp2y = pts[i + 1].y - (t[i + 1] * h) / 3
    d += ` C${cp1x.toFixed(2)},${cp1y.toFixed(2)} ${cp2x.toFixed(2)},${cp2y.toFixed(2)} ${pts[i + 1].x.toFixed(2)},${pts[i + 1].y.toFixed(2)}`
  }
  return d
}

const areaPath = (pts: Pt[], h: number): string =>
  `${wavePath(pts)} L${VIEW_W},${h} L0,${h} Z`

export const ThroughputChart = ({ samples, height = 116, class: className }: ThroughputChartProps) => {
  const box = typeof height === 'number' ? height : 132
  const gid = useMemo(() => `tc-${++chartSeq}`, [])
  const down = smooth(samples.map((s) => finite(s.down)))
  const up = smooth(samples.map((s) => finite(s.up)))
  const yMax = Math.max(1024, ...down, ...up) * 1.18
  const charted = samples.length >= 2
  const baseline = box - 0.75

  const series = [
    { key: 'down', colour: DOWN, pts: charted ? toCoords(down, yMax, box) : [] },
    { key: 'up', colour: UP, pts: charted ? toCoords(up, yMax, box) : [] },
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
            <stop offset="0%" stop-color={s.colour} stop-opacity="0.24" />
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
            <path d={areaPath(s.pts, box)} fill={`url(#${gid}-${s.key})`} />
            <path
              d={wavePath(s.pts)}
              fill="none"
              stroke={s.colour}
              stroke-width="1.75"
              stroke-linecap="round"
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
