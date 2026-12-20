/** The few Markdown marks of the release notes: `## ` titles, `- ` items, bold, emphasis and code. */
export function Notes({ text }: { text: string }) {
  const groups: { title: string; items: string[] }[] = []
  for (const line of text.split('\n')) {
    if (line.startsWith('## ')) groups.push({ title: line.slice(3), items: [] })
    else if (line.startsWith('- ')) {
      if (groups.length === 0) groups.push({ title: '', items: [] })
      groups[groups.length - 1].items.push(line.slice(2))
    }
  }
  return (
    <div className="space-y-10">
      {groups.map((g, i) => (
        <div key={i}>
          {groups.length > 1 && g.title && <h3 className="mb-4 text-sm text-faint">{g.title}</h3>}
          <ul className="divide-y divide-line border-y border-line">
            {g.items.map((item, j) => (
              <li key={j} className="max-w-none py-4 leading-7 text-muted">
                <Inline text={item} />
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  )
}

const Inline = ({ text }: { text: string }) =>
  text.split(/(\*\*[^*]+\*\*|\*[^*]+\*|`[^`]+`)/).map((part, i) => {
    if (part.startsWith('**')) return <strong key={i} className="font-medium text-fg">{part.slice(2, -2)}</strong>
    if (part.length > 2 && part.startsWith('*')) return <span key={i} className="text-fg">{part.slice(1, -1)}</span>
    if (part.length > 2 && part.startsWith('`')) return <code key={i} className="font-mono text-[0.9em] text-fg">{part.slice(1, -1)}</code>
    return part
  })
