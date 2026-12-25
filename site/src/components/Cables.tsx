import { useId } from 'react'

/** The drives of the picture, each one a flat cable: one wire per repository. */
type Point = [number, number]
interface Cable {
  drive: string
  points: Point[]
  wires: string[]
  tag: Point
}

const GAP = 9
const RADIUS = 72
const DIM = ['#30333b', '#3a3e48', '#454a55']

const wires = (colors: string) =>
  colors.split(' ').map((c, i) => (c === '-' ? DIM[i % 3] : `var(--color-wire-${c})`))

/** The window starts at y = 600; x = 0 is the middle of the page. */
const cables: Cable[] = [
  { drive: 'D:\\perso', points: [[820, -40], [820, 440], [388, 440], [388, 612]], wires: wires('- green - - amber - coral - - green'), tag: [388, 536] },
  { drive: 'C:\\travail', points: [[1600, 112], [212, 112], [212, 612]], wires: wires('- violet - amber - - violet - cyan - - violet'), tag: [212, 470] },
  { drive: 'E:\\clients', points: [[1600, 276], [540, 276], [540, 612]], wires: wires('- coral - - cyan - amber -'), tag: [540, 536] },
]

/** One wire of a cable, `shift` pixels beside its middle, with round corners that stay parallel. */
function wire(points: Point[], shift: number): string {
  const dirs = points.slice(1).map((p, i) => {
    const [dx, dy] = [p[0] - points[i][0], p[1] - points[i][1]]
    const length = Math.hypot(dx, dy)
    return [dx / length, dy / length]
  })
  const normal = (i: number) => [-dirs[i][1] * shift, dirs[i][0] * shift]
  const last = points.length - 1
  const [sx, sy] = normal(0)
  let d = `M${points[0][0] + sx} ${points[0][1] + sy}`
  for (let i = 1; i < last; i++) {
    const [ax, ay] = normal(i - 1)
    const [bx, by] = normal(i)
    const [x, y] = [points[i][0] + ax + bx, points[i][1] + ay + by]
    const turn = dirs[i - 1][0] * dirs[i][1] - dirs[i - 1][1] * dirs[i][0]
    const r = RADIUS - turn * shift
    d += `L${x - dirs[i - 1][0] * r} ${y - dirs[i - 1][1] * r}`
    d += `A${r} ${r} 0 0 ${turn > 0 ? 1 : 0} ${x + dirs[i][0] * r} ${y + dirs[i][1] * r}`
  }
  const [ex, ey] = normal(last - 1)
  return `${d}L${points[last][0] + ex} ${points[last][1] + ey}`
}

const drawn = cables.map((cable) => ({
  ...cable,
  paths: cable.wires.map((color, i) => ({ color, d: wire(cable.points, (i - (cable.wires.length - 1) / 2) * GAP) })),
}))

function Wires({ cable }: { cable: (typeof drawn)[number] }) {
  return cable.paths.map(({ d, color }, i) => (
    <g key={d} className="draw" style={{ animationDelay: `${i * 35}ms` }}>
      <path d={d} pathLength={1} stroke="var(--color-page)" strokeWidth={GAP + 1} />
      <path d={d} pathLength={1} stroke={color} strokeWidth={6} />
      <path d={d} pathLength={1} stroke="#fff" strokeOpacity={0.22} strokeWidth={1.25} />
    </g>
  ))
}

interface Props {
  label: string
  viewBox: string
  className: string
  /** A push of the demo leaves by the cable of its drive. */
  push: { drive: number; count: number }
}

export function Cables({ label, viewBox, className, push }: Props) {
  const clip = useId()
  const [d, c, e] = drawn
  const out = push.count > 0 ? drawn[push.drive] : undefined
  return (
    <svg viewBox={viewBox} role="img" aria-label={label} className={className} fill="none">
      <Wires cable={d} />
      <Wires cable={c} />
      <Wires cable={e} />
      {/* The cable of D: goes under that of E: at the top, over it here. */}
      <clipPath id={clip}>
        <rect x={484} y={380} width={112} height={120} />
      </clipPath>
      <g clipPath={`url(#${clip})`}>
        <Wires cable={d} />
      </g>
      {out && (
        <g key={push.count} className="push">
          {out.paths.map((p, i) => (
            <path key={p.d} d={p.d} pathLength={100} stroke="#fff" strokeWidth={4} strokeLinecap="round" style={{ animationDelay: `${(i % 4) * 60}ms` }} />
          ))}
        </g>
      )}
      {drawn.map((cable) => {
        const width = cable.wires.length * GAP + 14
        const label = Math.max(width, cable.drive.length * 8 + 24)
        const [x, y] = cable.tag
        const bottom = cable.points[cable.points.length - 1][0]
        return (
          <g key={cable.drive}>
            <rect x={x - label / 2} y={y - 15} width={label} height={30} rx={3} fill="var(--color-fg)" />
            <text x={x} y={y + 4.5} textAnchor="middle" fill="var(--color-page)" className="font-mono text-[13px] font-medium">
              {cable.drive}
            </text>
            <rect x={bottom - width / 2} y={584} width={width} height={20} rx={4} fill="#50555f" />
            <rect x={bottom - width / 2} y={584} width={width} height={1.5} rx={1} fill="#7b818d" />
          </g>
        )
      })}
    </svg>
  )
}
