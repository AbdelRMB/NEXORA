const paths = [
  'C:\\travail\\boutique-web',
  'C:\\travail\\api-commandes',
  'D:\\perso\\carnet-mobile',
  'D:\\perso\\blog',
  'D:\\archives\\jeu-2d',
  'E:\\clients\\vitrine',
  'E:\\clients\\outils-internes',
]

const ROW = 44
const LANE = 14
const LABEL = 208
const TRUNK = 100
const BOTTOM = 496

/** The repositories of three drives, drawn as branches that merge into the window below. */
export function Graph({ label }: { label: string }) {
  return (
    <svg viewBox={`0 0 440 ${BOTTOM}`} role="img" aria-label={label} className="h-full w-full" fill="none" strokeLinecap="round">
      {paths.map((path, i) => {
        const y = 44 + i * ROW
        const x = TRUNK + (i - 3) * LANE
        const turn = 10
        const merge = BOTTOM - 96
        const d = `M ${LABEL - 14} ${y} H ${x + turn} Q ${x} ${y} ${x} ${y + turn} V ${merge} C ${x} ${merge + 32} ${TRUNK} ${merge + 24} ${TRUNK} ${merge + 60}`
        const delay = { animationDelay: `${150 + i * 60}ms` }
        return (
          <g key={path}>
            <path d={d} pathLength={1} className="draw" style={delay} stroke="var(--color-line-strong)" strokeWidth={1.5} />
            <circle cx={LABEL - 10} cy={y} r={4} fill="var(--color-page)" stroke="var(--color-muted)" strokeWidth={1.5} className="rise" style={delay} />
            <text x={LABEL + 6} y={y + 4} fontSize={13} fill="var(--color-muted)" fontFamily="var(--font-mono)" className="rise" style={delay}>
              {path}
            </text>
          </g>
        )
      })}
      <path d={`M ${TRUNK} ${BOTTOM - 36} V ${BOTTOM}`} pathLength={1} className="draw" style={{ animationDelay: '900ms' }} stroke="var(--color-accent)" strokeWidth={3} />
      <circle cx={TRUNK} cy={BOTTOM - 36} r={6} fill="var(--color-accent)" className="rise" style={{ animationDelay: '800ms' }} />
    </svg>
  )
}
