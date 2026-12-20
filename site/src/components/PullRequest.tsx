import { Check, CircleCheck, GitPullRequest } from 'lucide-react'

import type { Copy } from '../copy'

const Ref = ({ name }: { name: string }) => <code className="rounded bg-active px-1.5 py-0.5 font-mono text-xs text-accent-fg">{name}</code>

export function PullRequest({ t }: { t: Copy['github']['pr'] }) {
  return (
    <div className="overflow-hidden rounded-xl border border-line-strong/70 bg-subtle text-sm">
      <div className="p-5 md:p-6">
        <p className="text-xl leading-7 font-medium">
          {t.title} <span className="font-normal text-faint">#128</span>
        </p>
        <div className="mt-3 flex flex-wrap items-center gap-x-2 gap-y-2 text-muted">
          <span className="flex items-center gap-1.5 text-added">
            <GitPullRequest size={16} strokeWidth={1.5} />
            {t.open}
          </span>
          <span>
            Noah Petit {t.meta} <Ref name="main" />
          </span>
        </div>
      </div>
      <div className="flex gap-3 border-t border-line p-5 md:px-6">
        <span className="grid size-8 shrink-0 place-items-center rounded-full bg-active text-xs font-medium" aria-hidden>
          CR
        </span>
        <div>
          <p className="flex items-center gap-2 leading-8">
            <Check size={16} strokeWidth={1.5} className="shrink-0 text-added" />
            {t.review}
          </p>
          <p className="mt-1 text-muted">{t.comment}</p>
        </div>
      </div>
      <div className="border-t border-line p-5 md:px-6">
        <p className="flex items-center gap-2 font-medium">
          <CircleCheck size={16} strokeWidth={1.5} className="text-added" />
          {t.checks}
        </p>
        <ul className="mt-3 space-y-2 pl-6 text-muted">
          {t.names.map((name, i) => (
            <li key={name} className="flex justify-between">
              {name}
              <span className="font-mono text-xs text-faint tabular-nums">{['1 min 42 s', '58 s', '31 s'][i]}</span>
            </li>
          ))}
        </ul>
      </div>
      <div className="flex items-center justify-between border-t border-line px-5 py-4 text-muted md:px-6">
        {t.files}
        <span className="font-mono text-xs tabular-nums">
          <span className="text-added">+86</span> <span className="text-deleted">−21</span>
        </span>
      </div>
    </div>
  )
}
