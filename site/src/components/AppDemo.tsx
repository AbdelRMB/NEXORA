import {
  ArrowUp,
  Check,
  ChevronDown,
  CircleCheck,
  FolderGit2,
  GitBranch,
  GitCommitHorizontal,
  GitPullRequest,
  LayoutDashboard,
  type LucideIcon,
  Minus,
  Plus,
  RefreshCw,
  SquareTerminal,
} from 'lucide-react'
import { type ReactNode, useEffect, useId, useRef, useState } from 'react'

import type { Copy } from '../copy'
import { type DemoCommit, type DemoFile, repos } from './demo-data'
import { Window } from './Window'

interface RepoState {
  branch: string
  staged: string[]
  done: string[]
  commits: string[]
  ahead: number
  fetched: boolean
}

const initial = (): RepoState[] =>
  repos.map((r) => ({ branch: r.branches[0], staged: [], done: [], commits: [], ahead: 0, fetched: false }))

const navIcons: LucideIcon[] = [LayoutDashboard, FolderGit2, GitPullRequest, SquareTerminal]

/** The GitHub tab of NEXORA with made-up repositories: stage, commit and push work. */
export function AppDemo({ t }: { t: Copy['demo'] }) {
  const [states, setStates] = useState(initial)
  const [index, setIndex] = useState(0)
  const [tab, setTab] = useState<'changes' | 'history'>('changes')
  const [path, setPath] = useState(repos[0].files[0].path)
  const [summary, setSummary] = useState('')
  const [busy, setBusy] = useState(false)
  const timer = useRef(0)
  useEffect(() => () => window.clearTimeout(timer.current), [])

  const repo = repos[index]
  const state = states[index]
  const update = (at: number, change: (s: RepoState) => Partial<RepoState>) =>
    setStates((all) => all.map((s, i) => (i === at ? { ...s, ...change(s) } : s)))

  const left = repo.files.filter((f) => !state.done.includes(f.path))
  const staged = left.filter((f) => state.staged.includes(f.path))
  const unstaged = left.filter((f) => !state.staged.includes(f.path))
  const shown = left.find((f) => f.path === path) ?? left[0]
  const canCommit = staged.length > 0 && summary.trim() !== ''

  const choose = (i: number) => {
    setIndex(i)
    setPath(repos[i].files[0].path)
    setSummary('')
  }
  const commit = () => {
    if (!canCommit) return
    update(index, (s) => ({
      done: [...s.done, ...s.staged],
      staged: [],
      commits: [summary.trim(), ...s.commits],
      ahead: s.ahead + 1,
    }))
    setSummary('')
  }
  const sync = () => {
    const at = index
    setBusy(true)
    timer.current = window.setTimeout(() => {
      update(at, () => ({ ahead: 0, fetched: true }))
      setBusy(false)
    }, 900)
  }
  const toggle = (files: DemoFile[], on: boolean) => {
    const paths = files.map((f) => f.path)
    update(index, (s) => ({
      staged: on ? [...s.staged, ...paths] : s.staged.filter((p) => !paths.includes(p)),
    }))
  }

  const history: DemoCommit[] = [...state.commits.map((subject) => ({ subject, author: t.you })), ...repo.history]

  return (
    <Window title="NEXORA" label={t.label}>
      <div className="flex">
        <div className="hidden w-48 shrink-0 space-y-0.5 border-r border-line bg-subtle p-2 lg:block" aria-hidden>
          {t.nav.map((name, i) => {
            const Icon = navIcons[i]
            return (
              <div
                key={name}
                className={`flex h-8 items-center gap-2.5 rounded-md px-2 ${i === 2 ? 'bg-active text-fg' : 'text-muted'}`}
              >
                <Icon size={16} strokeWidth={1.5} />
                {name}
              </div>
            )
          })}
        </div>

        <div className="min-w-0 flex-1">
          <div className="grid grid-cols-2 border-b border-line md:grid-cols-[minmax(0,280px)_minmax(0,220px)_minmax(0,240px)_1fr]">
            <Picker
              icon={FolderGit2}
              label={t.repository}
              value={repo.name}
              options={repos.map((r) => ({ id: r.name, text: r.name, hint: r.owner }))}
              onPick={(id) => choose(repos.findIndex((r) => r.name === id))}
            />
            <Picker
              icon={GitBranch}
              label={t.branch}
              value={state.branch}
              options={repo.branches.map((b) => ({ id: b, text: b }))}
              onPick={(branch) => update(index, () => ({ branch }))}
            />
            <button
              type="button"
              onClick={sync}
              disabled={busy}
              className={`col-span-2 flex h-14 items-center gap-3 border-t border-line px-4 text-left transition-colors duration-150 md:col-span-1 md:border-t-0 md:border-r ${
                state.ahead > 0 ? 'bg-accent text-white hover:bg-accent-hover' : 'hover:bg-raised'
              }`}
            >
              {state.ahead > 0 && !busy ? (
                <ArrowUp size={16} strokeWidth={1.5} className="shrink-0" />
              ) : (
                <RefreshCw size={16} strokeWidth={1.5} className={`shrink-0 ${busy ? 'animate-spin' : ''}`} />
              )}
              <span className="min-w-0">
                <span className={`block truncate text-xs ${state.ahead > 0 ? 'text-white/85' : 'text-muted'}`}>
                  {busy ? t.busy : state.ahead > 0 ? t.toPush(state.ahead) : state.fetched ? t.fetchedNow : t.fetched}
                </span>
                <span className="block font-medium">{state.ahead > 0 ? t.push : t.fetch}</span>
              </span>
            </button>
          </div>

          <div className="md:flex md:h-[432px]">
            <div className="flex flex-col border-line md:w-[280px] md:shrink-0 md:border-r">
              <div className="flex border-b border-line px-2">
                {(['changes', 'history'] as const).map((id) => (
                  <button
                    key={id}
                    type="button"
                    aria-pressed={tab === id}
                    onClick={() => setTab(id)}
                    className={`-mb-px flex h-10 items-center gap-2 border-b-2 px-2 transition-colors duration-150 ${
                      tab === id ? 'border-accent text-fg' : 'border-transparent text-muted hover:text-fg'
                    }`}
                  >
                    {t[id]}
                    {id === 'changes' && left.length > 0 && (
                      <span className="rounded bg-active px-1.5 text-xs text-muted tabular-nums">{left.length}</span>
                    )}
                  </button>
                ))}
              </div>

              {tab === 'changes' ? (
                <>
                  <div className="min-h-40 flex-1 overflow-y-auto py-1">
                    <Files title={t.staged} all={t.unstageAll} files={staged} one={t.unstage} on={false} {...{ toggle, shown, setPath }} />
                    <Files title={t.unstaged} all={t.stageAll} files={unstaged} one={t.stage} on {...{ toggle, shown, setPath }} />
                    {left.length === 0 && <p className="px-3 py-3 text-muted">{t.clean}</p>}
                  </div>
                  <form
                    className="space-y-2 border-t border-line p-3"
                    onSubmit={(e) => {
                      e.preventDefault()
                      commit()
                    }}
                  >
                    <input
                      value={summary}
                      onChange={(e) => setSummary(e.target.value)}
                      maxLength={72}
                      placeholder={t.summary}
                      aria-label={t.summary}
                      className="h-9 w-full rounded-md border border-line-strong bg-raised px-2.5 text-base placeholder:text-faint md:text-[13px]"
                    />
                    <button
                      type="submit"
                      disabled={!canCommit}
                      className="flex h-9 w-full items-center justify-center gap-2 rounded-md bg-accent font-medium text-white transition-colors duration-150 hover:bg-accent-hover disabled:bg-active disabled:text-faint"
                    >
                      <GitCommitHorizontal size={16} strokeWidth={1.5} className="shrink-0" />
                      <span className="truncate">
                        {left.length > 0 && staged.length === 0 ? t.stageFirst : t.commit(state.branch)}
                      </span>
                    </button>
                  </form>
                </>
              ) : (
                <ol className="min-h-40 flex-1 overflow-y-auto py-1">
                  {history.map((c, i) => (
                    <li key={history.length - i} className="relative py-2 pr-3 pl-9">
                      <span className="absolute top-0 bottom-0 left-4 w-px bg-line-strong" aria-hidden />
                      <span
                        className={`absolute top-3.5 left-[13px] size-[7px] rounded-full ${i < state.ahead ? 'bg-accent-fg' : 'bg-faint'}`}
                        aria-hidden
                      />
                      <span className="block truncate">{c.subject}</span>
                      <span className="block truncate text-xs text-muted">{c.author}</span>
                    </li>
                  ))}
                </ol>
              )}
            </div>

            <div className="min-w-0 flex-1 border-t border-line md:border-t-0">
              {shown ? (
                <Diff file={shown} />
              ) : (
                <div className="flex h-full min-h-48 flex-col items-center justify-center gap-2 p-6 text-center">
                  <CircleCheck size={24} strokeWidth={1.5} className="text-added" />
                  <p className="text-base font-medium">{t.clean}</p>
                  <p className="text-muted">{state.ahead > 0 ? t.cleanPush : t.cleanDone}</p>
                </div>
              )}
            </div>
          </div>
        </div>
      </div>
    </Window>
  )
}

interface FilesProps {
  title: string
  all: string
  files: DemoFile[]
  one: (file: string) => string
  on: boolean
  toggle: (files: DemoFile[], on: boolean) => void
  shown?: DemoFile
  setPath: (path: string) => void
}

function Files({ title, all, files, one, on, toggle, shown, setPath }: FilesProps) {
  if (files.length === 0) return null
  const Icon = on ? Plus : Minus
  const action = (label: string, run: () => void): ReactNode => (
    <button
      type="button"
      title={label}
      aria-label={label}
      onClick={run}
      className="grid size-7 shrink-0 place-items-center rounded text-muted transition-colors duration-150 hover:bg-active hover:text-fg"
    >
      <Icon size={15} strokeWidth={1.5} />
    </button>
  )
  return (
    <>
      <div className="flex h-8 items-center pr-1.5 pl-3 text-xs text-muted">
        <span className="flex-1">
          {title} <span className="tabular-nums text-faint">{files.length}</span>
        </span>
        {action(all, () => toggle(files, on))}
      </div>
      {files.map((f) => {
        const cut = f.path.lastIndexOf('/') + 1
        return (
          <div key={f.path} className={`flex h-8 items-center pr-1.5 ${shown === f ? 'bg-active' : 'hover:bg-raised'}`}>
            <button
              type="button"
              onClick={() => setPath(f.path)}
              aria-pressed={shown === f}
              className="flex h-8 min-w-0 flex-1 items-center gap-2 pl-3 text-left"
            >
              <span className="w-3 font-mono text-xs text-modified">M</span>
              <span className="shrink-0">{f.path.slice(cut)}</span>
              <span className="truncate text-xs text-faint">{f.path.slice(0, cut)}</span>
            </button>
            {action(one(f.path), () => toggle([f], on))}
          </div>
        )
      })}
    </>
  )
}

const rowColor = { '+': 'bg-added/12', '-': 'bg-deleted/12', ' ': '' }
const signColor = { '+': 'text-added', '-': 'text-deleted', ' ': 'text-faint' }

function Diff({ file }: { file: DemoFile }) {
  let before = 11
  let after = 11
  return (
    <div className="flex h-full flex-col">
      <div className="flex h-10 shrink-0 items-center border-b border-line px-4 font-mono text-xs text-muted">{file.path}</div>
      <div className="flex-1 overflow-auto py-2 font-mono text-xs leading-5" tabIndex={0} role="region" aria-label={file.path}>
        <div className="w-max min-w-full">
          {file.lines.map((l, i) => {
            if (l.kind !== '+') before += 1
            if (l.kind !== '-') after += 1
            return (
              <div key={i} className={`flex pr-4 ${rowColor[l.kind]}`}>
                <span className="w-10 shrink-0 pr-2 text-right text-faint select-none">{l.kind === '+' ? '' : before}</span>
                <span className="w-10 shrink-0 pr-3 text-right text-faint select-none">{l.kind === '-' ? '' : after}</span>
                <span className={`w-4 shrink-0 ${signColor[l.kind]}`}>{l.kind}</span>
                <span className="whitespace-pre">{l.text}</span>
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}

interface PickerProps {
  icon: LucideIcon
  label: string
  value: string
  options: { id: string; text: string; hint?: string }[]
  onPick: (id: string) => void
}

function Picker({ icon: Icon, label, value, options, onPick }: PickerProps) {
  const [open, setOpen] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  const id = useId()
  useEffect(() => {
    if (!open) return
    const close = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false)
    }
    document.addEventListener('pointerdown', close)
    return () => document.removeEventListener('pointerdown', close)
  }, [open])
  return (
    <div
      ref={root}
      className="relative border-r border-line"
      onKeyDown={(e) => {
        if (e.key === 'Escape') setOpen(false)
      }}
    >
      <button
        type="button"
        aria-expanded={open}
        aria-controls={id}
        onClick={() => setOpen(!open)}
        className={`flex h-14 w-full items-center gap-3 px-4 text-left transition-colors duration-150 ${open ? 'bg-active' : 'hover:bg-raised'}`}
      >
        <Icon size={16} strokeWidth={1.5} className="hidden shrink-0 text-muted sm:block" />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-xs text-muted">{label}</span>
          <span className="block truncate font-medium">{value}</span>
        </span>
        <ChevronDown size={14} strokeWidth={1.5} className="shrink-0 text-muted" />
      </button>
      {open && (
        <ul id={id} className="absolute top-full right-0 left-0 z-10 mt-1 rounded-lg border border-line-strong bg-raised p-1 shadow-[0_8px_24px_rgba(0,0,0,0.4)]">
          {options.map((o) => (
            <li key={o.id}>
              <button
                type="button"
                onClick={() => {
                  onPick(o.id)
                  setOpen(false)
                }}
                className="flex h-9 w-full items-center gap-2 rounded px-2 text-left hover:bg-active"
              >
                <Check size={14} strokeWidth={1.5} className={`shrink-0 ${o.id === value ? '' : 'invisible'}`} />
                <span className="truncate">{o.text}</span>
                {o.hint && <span className="ml-auto hidden truncate text-xs text-faint sm:block">{o.hint}</span>}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
