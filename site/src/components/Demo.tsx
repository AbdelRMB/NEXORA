import {
  ArrowLeft,
  ArrowUp,
  Check,
  ChevronDown,
  CircleCheck,
  Code,
  FolderGit2,
  GitBranch,
  GitCommitHorizontal,
  ListTodo,
  type LucideIcon,
  Minus,
  Plus,
  RefreshCw,
  SquareTerminal,
} from 'lucide-react'
import { type ReactNode, useEffect, useId, useRef, useState } from 'react'

import type { Copy } from '../copy'
import { type DemoFile, repos, serverLines } from './demo-data'
import { Window } from './Window'

type Tab = 'editor' | 'git' | 'terminals' | 'tasks'
interface Line {
  text: string
  kind?: 'command' | 'added' | 'deleted' | 'muted'
}
interface State {
  staged: string[]
  done: string[]
  commits: string[]
  ahead: number
  lines: Line[]
  tasks: number[]
}

const tabs: [Tab, LucideIcon][] = [
  ['editor', Code],
  ['git', GitBranch],
  ['terminals', SquareTerminal],
  ['tasks', ListTodo],
]
const initial = (): State[] => repos.map(() => ({ staged: [], done: [], commits: [], ahead: 0, lines: [], tasks: [0, 1, 2] }))
const calm = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches

/** Ticks while the window is on screen: the dev servers of the projects write. */
function useTick(root: React.RefObject<HTMLElement | null>) {
  const [tick, setTick] = useState(12)
  useEffect(() => {
    let timer = 0
    const watch = new IntersectionObserver(([entry]) => {
      window.clearInterval(timer)
      if (entry.isIntersecting && !calm()) timer = window.setInterval(() => setTick((n) => n + 1), 2400)
    })
    if (root.current) watch.observe(root.current)
    return () => {
      watch.disconnect()
      window.clearInterval(timer)
    }
  }, [root])
  return tick
}

/**
 * The project mode of NEXORA, with made-up projects. Git follows what is typed in the terminal, and the servers of
 * the other projects go on while one is shown.
 */
export function Demo({ t, onPush }: { t: Copy['demo']; onPush: (drive: number) => void }) {
  const [states, setStates] = useState(initial)
  const [index, setIndex] = useState<number | null>(0)
  const [tab, setTab] = useState<Tab>('git')
  const [path, setPath] = useState(repos[0].files[0].path)
  const root = useRef<HTMLDivElement>(null)
  const tick = useTick(root)

  const at = index ?? 0
  const repo = repos[at]
  const state = states[at]
  const update = (change: (s: State) => Partial<State>) =>
    setStates((all) => all.map((s, i) => (i === at ? { ...s, ...change(s) } : s)))
  const left = (s: State, i = at) => repos[i].files.filter((f) => !s.done.includes(f.path))
  const files = left(state)
  const shown = files.find((f) => f.path === path) ?? files[0]

  const choose = (i: number) => {
    setIndex(i)
    setPath(repos[i].files[0].path)
  }
  const stage = (paths: string[], on: boolean) =>
    update((s) => ({ staged: on ? [...new Set([...s.staged, ...paths])] : s.staged.filter((p) => !paths.includes(p)) }))
  const commit = (subject: string) =>
    update((s) => ({ done: [...s.done, ...s.staged], staged: [], commits: [subject, ...s.commits], ahead: s.ahead + 1 }))
  const push = () => {
    if (state.ahead > 0) onPush(repo.drive)
    update(() => ({ ahead: 0 }))
  }

  const run = (typed: string) => {
    const line = typed.trim()
    const say = (...lines: Line[]) => update((s) => ({ lines: [...s.lines, { text: line, kind: 'command' as const }, ...lines].slice(-40) }))
    const message = /^git commit\s+(?:-a?m)\s+["']?(.+?)["']?$/.exec(line)?.[1]
    if (line === '') return
    if (line === 'clear' || line === 'cls') return update(() => ({ lines: [] }))
    if (/^git add\s+\S/.test(line)) {
      const what = line.replace(/^git add\s+/, '')
      const found = files.filter((f) => what === '.' || what === '-A' || f.path.startsWith(what))
      if (found.length === 0) return say({ text: `fatal: pathspec '${what}' did not match any files`, kind: 'deleted' })
      stage(found.map((f) => f.path), true)
      return say()
    }
    if (line === 'git status') {
      const staged = files.filter((f) => state.staged.includes(f.path))
      const rest = files.filter((f) => !state.staged.includes(f.path))
      return say(
        { text: `On branch ${repo.branch}` },
        ...(state.ahead ? [{ text: `Your branch is ahead of 'origin/${repo.branch}' by ${state.ahead} commit${state.ahead > 1 ? 's' : ''}.` }] : []),
        ...staged.map((f): Line => ({ text: `        modified:   ${f.path}`, kind: 'added' })),
        ...rest.map((f): Line => ({ text: `        modified:   ${f.path}`, kind: 'deleted' })),
        ...(files.length === 0 ? [{ text: 'nothing to commit, working tree clean' }] : []),
      )
    }
    if (message) {
      if (state.staged.length === 0) return say({ text: 'no changes added to commit (use "git add")', kind: 'deleted' })
      const count = state.staged.length
      commit(message)
      return say({ text: `[${repo.branch}] ${message}` }, { text: ` ${count} file${count > 1 ? 's' : ''} changed` })
    }
    if (line === 'git push') {
      if (state.ahead === 0) return say({ text: 'Everything up-to-date' })
      push()
      return say({ text: `To github.com:${repo.owner}/${repo.name}.git` }, { text: `   ${repo.branch} -> ${repo.branch}`, kind: 'added' })
    }
    return say({ text: t.unknown, kind: 'muted' })
  }

  const next =
    files.length > 0 && state.staged.length === 0
      ? 'git add .'
      : state.staged.length > 0
        ? `git commit -m "${repo.subject}"`
        : state.ahead > 0
          ? 'git push'
          : 'git status'

  return (
    <div ref={root}>
      <Window title="NEXORA" label={t.label}>
        <div className="flex h-12 items-center gap-2 border-b border-line px-2">
          {index === null ? (
            <span className="px-2 font-medium">{t.global}</span>
          ) : (
            <>
              <button
                type="button"
                onClick={() => setIndex(null)}
                className="flex h-8 items-center gap-2 rounded-md px-2 text-muted transition-colors duration-150 hover:bg-raised hover:text-fg"
              >
                <ArrowLeft size={16} strokeWidth={1.5} />
                <span className="max-sm:sr-only">{t.global}</span>
              </button>
              <span className="h-4 w-px bg-line" aria-hidden />
              <Picker value={at} onPick={choose} label={t.switch} />
              <span className="truncate text-muted max-sm:hidden">
                <span className="px-1 text-faint">›</span> {t.tabs[tab]}
              </span>
            </>
          )}
        </div>

        {index === null ? (
          <Global t={t} states={states} tick={tick} left={left} open={choose} />
        ) : (
          <div className="flex flex-col md:h-[592px] md:flex-row">
            <div className="flex shrink-0 gap-0.5 overflow-x-auto border-b border-line bg-subtle p-2 md:w-44 md:flex-col md:border-r md:border-b-0">
              {tabs.map(([id, Icon]) => (
                <button
                  key={id}
                  type="button"
                  aria-pressed={tab === id}
                  onClick={() => setTab(id)}
                  className={`flex h-9 shrink-0 items-center gap-2.5 rounded-md px-2.5 transition-colors duration-150 ${
                    tab === id ? 'bg-active text-fg' : 'text-muted hover:bg-raised hover:text-fg'
                  }`}
                >
                  <Icon size={16} strokeWidth={1.5} />
                  {t.tabs[id]}
                  {id === 'git' && files.length > 0 && <span className="ml-auto text-xs text-faint tabular-nums">{files.length}</span>}
                </button>
              ))}
            </div>

            <div className="flex min-w-0 flex-1 flex-col">
              {tab !== 'terminals' && (
                <div className="min-h-0 flex-1">
                  {tab === 'git' && <Git t={t} {...{ repo, state, files, shown, setPath, stage, commit, push }} />}
                  {tab === 'editor' && <Editor file={repo.files.find((f) => f.path === path) ?? repo.files[0]} files={repo.files} open={setPath} />}
                  {tab === 'tasks' && (
                    <Tasks t={t} tasks={t.tasks[at]} places={state.tasks} move={(i) => update((s) => ({ tasks: s.tasks.map((p, j) => (j === i ? (p + 1) % 3 : p)) }))} />
                  )}
                </div>
              )}
              <Terminal key={at} t={t} repo={at} lines={state.lines} tick={tick} next={next} run={run} full={tab === 'terminals'} />
            </div>
          </div>
        )}
      </Window>
    </div>
  )
}

interface GlobalProps {
  t: Copy['demo']
  states: State[]
  tick: number
  left: (s: State, i: number) => DemoFile[]
  open: (i: number) => void
}

/** Every project, with the last line of its server: they go on. */
function Global({ t, states, tick, left, open }: GlobalProps) {
  return (
    <div className="md:h-[592px]">
      <p className="px-4 pt-5 pb-3 text-muted">{t.globalHint}</p>
      <ul className="border-t border-line">
        {repos.map((r, i) => {
          const count = left(states[i], i).length
          return (
            <li key={r.name} className="border-b border-line">
              <button type="button" onClick={() => open(i)} className="grid w-full gap-x-6 gap-y-2 px-4 py-4 text-left transition-colors duration-150 hover:bg-raised md:grid-cols-[220px_1fr]">
                <span className="flex items-center gap-2.5 font-medium">
                  <FolderGit2 size={16} strokeWidth={1.5} className="text-muted" />
                  {r.name}
                </span>
                <span className="flex items-center gap-2 text-muted">
                  <span className={`size-1.5 rounded-full ${count ? 'bg-modified' : 'bg-added'}`} aria-hidden />
                  {count ? t.changed(count) : t.clean}
                </span>
                <span className="truncate font-mono text-xs leading-5 text-faint md:col-start-2">{serverLines(i, tick, 1)[0]}</span>
              </button>
            </li>
          )
        })}
      </ul>
    </div>
  )
}

interface GitProps {
  t: Copy['demo']
  repo: (typeof repos)[number]
  state: State
  files: DemoFile[]
  shown?: DemoFile
  setPath: (path: string) => void
  stage: (paths: string[], on: boolean) => void
  commit: (subject: string) => void
  push: () => void
}

function Git({ t, repo, state, files, shown, setPath, stage, commit, push }: GitProps) {
  const [summary, setSummary] = useState('')
  const staged = files.filter((f) => state.staged.includes(f.path))
  const unstaged = files.filter((f) => !state.staged.includes(f.path))
  const ready = staged.length > 0 && summary.trim() !== ''
  return (
    <div className="flex h-full flex-col">
      <div className="flex h-12 shrink-0 items-center gap-3 border-b border-line px-3">
        <span className="flex min-w-0 items-center gap-2 font-medium">
          <GitBranch size={16} strokeWidth={1.5} className="shrink-0 text-muted" />
          <span className="truncate">{repo.branch}</span>
        </span>
        <button
          type="button"
          onClick={push}
          disabled={state.ahead === 0}
          className={`ml-auto flex h-8 shrink-0 items-center gap-2 rounded-md px-3 font-medium transition-colors duration-150 ${
            state.ahead ? 'bg-accent text-white hover:bg-accent-hover' : 'text-faint'
          }`}
        >
          {state.ahead ? <ArrowUp size={16} strokeWidth={1.5} /> : <RefreshCw size={16} strokeWidth={1.5} />}
          {state.ahead ? t.push(state.ahead) : t.upToDate}
        </button>
      </div>
      <div className="min-h-0 flex-1 md:flex">
        <div className="flex flex-col border-line md:w-[264px] md:shrink-0 md:border-r">
          <div className="min-h-36 flex-1 overflow-y-auto py-1">
            <Files title={t.staged} all={t.unstageAll} files={staged} one={t.unstage} on={false} {...{ stage, shown, setPath }} />
            <Files title={t.unstaged} all={t.stageAll} files={unstaged} one={t.stage} on {...{ stage, shown, setPath }} />
            {state.commits.map((c, i) => (
              <p key={state.commits.length - i} className="flex h-8 items-center gap-2 px-3 text-muted">
                <GitCommitHorizontal size={16} strokeWidth={1.5} className={`shrink-0 ${i < state.ahead ? 'text-accent-fg' : 'text-faint'}`} />
                <span className="truncate">{c}</span>
              </p>
            ))}
          </div>
          <form
            className="space-y-2 border-t border-line p-3"
            onSubmit={(e) => {
              e.preventDefault()
              if (!ready) return
              commit(summary.trim())
              setSummary('')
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
              disabled={!ready}
              className="flex h-9 w-full items-center justify-center gap-2 rounded-md bg-accent px-2 font-medium text-white transition-colors duration-150 hover:bg-accent-hover disabled:bg-active disabled:text-faint"
            >
              <span className="truncate">{files.length > 0 && staged.length === 0 ? t.stageFirst : t.commit(repo.branch)}</span>
            </button>
          </form>
        </div>
        <div className="min-w-0 flex-1 border-t border-line md:border-t-0">
          {shown ? (
            <Diff file={shown} />
          ) : (
            <div className="flex h-full min-h-40 flex-col items-center justify-center gap-2 p-6 text-center">
              <CircleCheck size={24} strokeWidth={1.5} className="text-added" />
              <p className="text-base font-medium">{t.clean}</p>
              <p className="text-muted">{state.ahead > 0 ? t.cleanPush : t.cleanDone}</p>
            </div>
          )}
        </div>
      </div>
    </div>
  )
}

interface FilesProps {
  title: string
  all: string
  files: DemoFile[]
  one: (file: string) => string
  on: boolean
  stage: (paths: string[], on: boolean) => void
  shown?: DemoFile
  setPath: (path: string) => void
}

function Files({ title, all, files, one, on, stage, shown, setPath }: FilesProps) {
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
      <Icon size={16} strokeWidth={1.5} />
    </button>
  )
  return (
    <>
      <div className="flex h-8 items-center pr-1.5 pl-3 text-xs text-muted">
        <span className="flex-1">
          {title} <span className="text-faint tabular-nums">{files.length}</span>
        </span>
        {action(all, () => stage(files.map((f) => f.path), on))}
      </div>
      {files.map((f) => {
        const cut = f.path.lastIndexOf('/') + 1
        return (
          <div key={f.path} className={`flex h-8 items-center pr-1.5 ${shown === f ? 'bg-active' : 'hover:bg-raised'}`}>
            <button type="button" onClick={() => setPath(f.path)} aria-pressed={shown === f} className="flex h-8 min-w-0 flex-1 items-center gap-2 pl-3 text-left">
              <span className="w-3 font-mono text-xs text-modified">M</span>
              <span className="shrink-0">{f.path.slice(cut)}</span>
              <span className="truncate text-xs text-faint">{f.path.slice(0, cut)}</span>
            </button>
            {action(one(f.path), () => stage([f.path], on))}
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
    <div className="h-full overflow-auto py-2 font-mono text-xs leading-5 max-md:max-h-60" tabIndex={0} role="region" aria-label={file.path}>
      <div className="w-max min-w-full">
        {file.lines.map((l, i) => {
          if (l.kind !== '+') before += 1
          if (l.kind !== '-') after += 1
          return (
            <div key={i} className={`flex pr-4 ${rowColor[l.kind]}`}>
              <span className="w-10 shrink-0 pr-2 text-right text-faint select-none">{l.kind === '+' ? '' : before}</span>
              <span className="w-10 shrink-0 pr-3 text-right text-faint select-none">{l.kind === '-' ? '' : after}</span>
              <span className={`w-4 shrink-0 ${signColor[l.kind]}`}>{l.kind}</span>
              <span className="whitespace-pre">
                <Tokens text={l.text} />
              </span>
            </div>
          )
        })}
      </div>
    </div>
  )
}

const TOKEN = /('[^']*'|"[^"]*"|\b(?:import|from|export|const|function|return|pub|async|fn|let|await|final|for|in|it|describe|use)\b)/

/** Strings and keywords, enough for a few lines. */
const Tokens = ({ text }: { text: string }) =>
  text.split(TOKEN).map((part, i) => (i % 2 ? <span key={i} className={/^['"]/.test(part) ? 'text-code-string' : 'text-accent-fg'}>{part}</span> : part))

function Editor({ file, files, open }: { file: DemoFile; files: DemoFile[]; open: (path: string) => void }) {
  const lines = file.lines.filter((l) => l.kind !== '-')
  return (
    <div className="h-full md:flex">
      <div className="border-line py-2 max-md:border-b md:w-[264px] md:shrink-0 md:border-r">
        {files.map((f) => (
          <button
            key={f.path}
            type="button"
            aria-pressed={f === file}
            onClick={() => open(f.path)}
            className={`flex h-8 w-full items-center gap-2 px-3 text-left ${f === file ? 'bg-active' : 'text-muted hover:bg-raised hover:text-fg'}`}
          >
            <span className="truncate">{f.path}</span>
            <span className="ml-auto font-mono text-xs text-modified">M</span>
          </button>
        ))}
      </div>
      <div className="min-w-0 flex-1 overflow-auto py-2 font-mono text-xs leading-5" tabIndex={0} role="region" aria-label={file.path}>
        {lines.map((l, i) => (
          <div key={i} className="flex">
            <span className="w-12 shrink-0 pr-3 text-right text-faint select-none">{i + 1}</span>
            <span className={`mr-3 w-0.5 shrink-0 ${l.kind === '+' ? 'bg-added' : ''}`} aria-hidden />
            <span className="whitespace-pre">
              <Tokens text={l.text} />
            </span>
          </div>
        ))}
      </div>
    </div>
  )
}

function Tasks({ t, tasks, places, move }: { t: Copy['demo']; tasks: string[]; places: number[]; move: (i: number) => void }) {
  return (
    <div className="grid h-full gap-3 p-3 md:grid-cols-3">
      {t.columns.map((name, column) => (
        <div key={name} className="rounded-lg bg-subtle p-2">
          <p className="px-1 pt-1 pb-2 text-muted">
            {name} <span className="text-faint tabular-nums">{places.filter((p) => p === column).length}</span>
          </p>
          <div className="space-y-2">
            {tasks.map((task, i) =>
              places[i] === column ? (
                <button
                  key={task}
                  type="button"
                  title={t.move}
                  onClick={() => move(i)}
                  className={`w-full rounded-md border border-line bg-raised p-3 text-left transition-colors duration-150 hover:border-line-strong ${column === 2 ? 'text-faint line-through' : ''}`}
                >
                  {task}
                </button>
              ) : null,
            )}
          </div>
        </div>
      ))}
    </div>
  )
}

interface TerminalProps {
  t: Copy['demo']
  repo: number
  lines: Line[]
  tick: number
  next: string
  run: (line: string) => void
  full: boolean
}

const lineColor = { command: 'text-fg', added: 'text-added', deleted: 'text-deleted', muted: 'text-faint' }

function Terminal({ t, repo, lines, tick, next, run, full }: TerminalProps) {
  const [server, setServer] = useState(false)
  const [typed, setTyped] = useState('')
  const screen = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (screen.current) screen.current.scrollTop = screen.current.scrollHeight
  }, [lines, server, tick])
  const prompt = `PS ${repos[repo].place}\\${repos[repo].name}>`
  const tabs: [boolean, string][] = [
    [false, 'PowerShell'],
    [true, repos[repo].server],
  ]
  return (
    <div className={`flex flex-col border-t border-line bg-subtle ${full ? 'h-80 md:h-full' : 'h-60 md:h-[208px]'}`}>
      <div className="flex h-9 shrink-0 items-center gap-1 px-2">
        {tabs.map(([on, name]) => (
          <button
            key={name}
            type="button"
            aria-pressed={server === on}
            onClick={() => setServer(on)}
            className={`flex h-7 items-center gap-2 rounded px-2 text-xs transition-colors duration-150 ${server === on ? 'bg-active text-fg' : 'text-muted hover:text-fg'}`}
          >
            {on && <span className="size-1.5 rounded-full bg-added" aria-hidden />}
            {name}
          </button>
        ))}
      </div>
      <div ref={screen} className="min-h-0 flex-1 overflow-y-auto px-4 pb-3 font-mono text-xs leading-5" tabIndex={0} role="region" aria-label={t.terminal}>
        {server ? (
          serverLines(repo, tick, 18).map((l) => (
            <p key={l} className="whitespace-pre-wrap text-muted">
              {l}
            </p>
          ))
        ) : (
          <>
            {lines.map((l, i) => (
              <p key={i} className={`whitespace-pre-wrap ${l.kind ? lineColor[l.kind] : 'text-muted'}`}>
                {l.kind === 'command' && <span className="text-faint max-md:hidden">{prompt} </span>}
                {l.text}
              </p>
            ))}
            <form
              className="flex items-center gap-2"
              onSubmit={(e) => {
                e.preventDefault()
                run(typed)
                setTyped('')
              }}
            >
              <span className="shrink-0 text-faint max-md:hidden">{prompt}</span>
              <input
                value={typed}
                onChange={(e) => setTyped(e.target.value)}
                aria-label={t.command}
                spellCheck={false}
                autoCapitalize="off"
                autoComplete="off"
                className="h-6 min-w-0 flex-1 bg-transparent text-base caret-accent-fg outline-none md:text-xs"
              />
            </form>
          </>
        )}
      </div>
      {!server && (
        <div className="flex shrink-0 items-center gap-3 border-t border-line px-3 py-2 text-xs text-muted">
          <span className="shrink-0">{t.tryIt}</span>
          <button
            type="button"
            onClick={() => run(next)}
            className="min-w-0 truncate rounded border border-line-strong bg-raised px-2 py-1 font-mono text-fg transition-colors duration-150 hover:bg-active"
          >
            {next}
          </button>
        </div>
      )}
    </div>
  )
}

function Picker({ value, onPick, label }: { value: number; onPick: (i: number) => void; label: string }) {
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
      className="relative"
      onKeyDown={(e) => {
        if (e.key === 'Escape') setOpen(false)
      }}
    >
      <button
        type="button"
        title={label}
        aria-expanded={open}
        aria-controls={id}
        onClick={() => setOpen(!open)}
        className="flex h-8 items-center gap-2 rounded-md bg-active px-2.5 font-medium transition-colors duration-150 hover:bg-line-strong"
      >
        <FolderGit2 size={16} strokeWidth={1.5} />
        {repos[value].name}
        <ChevronDown size={14} strokeWidth={1.5} className="text-muted" />
      </button>
      {open && (
        <ul id={id} className="absolute top-full left-0 z-10 mt-1 w-56 rounded-lg border border-line-strong bg-raised p-1 shadow-[0_8px_24px_rgba(0,0,0,0.4)]">
          {repos.map((r, i) => (
            <li key={r.name}>
              <button
                type="button"
                onClick={() => {
                  onPick(i)
                  setOpen(false)
                }}
                className="flex h-9 w-full items-center gap-2 rounded px-2 text-left hover:bg-active"
              >
                <Check size={14} strokeWidth={1.5} className={`shrink-0 ${i === value ? '' : 'invisible'}`} />
                {r.name}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
