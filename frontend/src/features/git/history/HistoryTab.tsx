import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { Copy, History, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@/shared/i18n/format";
import { type GitCommit, ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  cn,
  EmptyState,
  ErrorState,
  IconButton,
  RelativeTime,
  SearchInput,
  SegmentedControl,
  Skeleton,
  toast,
} from "@/shared/ui";

import { DiffOptions, useDiffPrefs } from "../diff/ChangeDiff";
import { FileDiffView } from "../diff/FileDiffView";
import { CommitActions } from "./CommitActions";

const PAGE = 200;

const HEAD_PREFIX = "HEAD -> ";

/** "HEAD -> main" is shown as "main". */
function refLabel(ref: string): string {
  return ref.startsWith(HEAD_PREFIX) ? ref.slice(HEAD_PREFIX.length) : ref;
}
const ROW = 44;

function CommitDetail({ projectId, hash }: { projectId: string; hash: string }) {
  const { t } = useTranslation();
  const format = useFormat();
  const mode = useDiffPrefs((s) => s.mode);
  const detail = useQuery({
    queryKey: queryKeys.git.commit(projectId, hash),
    queryFn: () => ipc.git.commitDetail(projectId, hash),
  });
  const [file, setFile] = useState(0);
  if (detail.isPending) return <Skeleton className="m-3 h-24" />;
  if (detail.isError)
    return <ErrorState error={detail.error} onRetry={() => void detail.refetch()} />;
  const { commit, truncated } = detail.data;
  const files = detail.data.files ?? [];
  const current = files[Math.min(file, files.length - 1)];
  return (
    <div className="flex h-full min-h-0 flex-col">
      <header className="border-border flex flex-col gap-1 border-b p-3">
        <h3 className="text-sm font-semibold" data-selectable>
          {commit.subject}
        </h3>
        <p className="text-muted flex flex-wrap items-center gap-x-2 text-xs" data-selectable>
          <span>
            {commit.authorName} &lt;{commit.authorEmail}&gt;
          </span>
          <span>{format.dateTime(commit.authorTime)}</span>
          <span className="font-mono">{commit.hash.slice(0, 10)}</span>
          <IconButton
            size="xs"
            icon={Copy}
            label={t("git:history.copyHash")}
            onClick={() => {
              void ipc.clipboard.writeText(commit.hash).then(() => {
                toast.success(t("git:history.hashCopied"));
              });
            }}
          />
          {(commit.parents ?? []).length > 1 && <Badge>{t("git:history.merge")}</Badge>}
          <span className="flex-1" />
          <CommitActions projectId={projectId} commit={commit} />
        </p>
      </header>
      <div className="flex min-h-0 flex-1">
        <ul
          aria-label={t("git:history.files")}
          className="border-border w-64 shrink-0 overflow-auto border-r py-1"
        >
          {files.map((f, i) => (
            <li key={f.path}>
              <button
                type="button"
                onClick={() => {
                  setFile(i);
                }}
                className={cn(
                  "hover:bg-surface-hover flex w-full items-center gap-2 px-2 py-1 text-left text-xs",
                  i === file && "bg-accent/15",
                )}
              >
                <span className="min-w-0 flex-1 truncate" title={f.path}>
                  {f.path}
                </span>
                <span className="text-success">+{f.additions}</span>
                <span className="text-danger">-{f.deletions}</span>
              </button>
            </li>
          ))}
        </ul>
        <div className="min-w-0 flex-1 overflow-auto">
          <div className="border-border flex justify-end border-b px-3 py-1.5">
            <DiffOptions />
          </div>
          {truncated && (
            <p className="text-warning px-3 py-1 text-xs">{t("git:history.truncated")}</p>
          )}
          {current && <FileDiffView file={current} mode={mode} />}
        </div>
      </div>
    </div>
  );
}

/** History file filter, set from the changes list ("History of this file"). */
export interface HistoryTabProps {
  projectId: string;
  path: string;
  onClearPath: () => void;
}

/** Paged history, searchable, with the detail of the selected commit. */
export function HistoryTab({ projectId, path, onClearPath }: HistoryTabProps) {
  const { t } = useTranslation();
  const [scope, setScope] = useState<"branch" | "all">("branch");
  const [input, setInput] = useState("");
  const [search, setSearch] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  useEffect(() => {
    const timer = setTimeout(() => {
      setSearch(input.trim());
    }, 250);
    return () => {
      clearTimeout(timer);
    };
  }, [input]);
  const request = { ref: "", all: scope === "all", path, search, max: PAGE };
  const log = useInfiniteQuery({
    queryKey: queryKeys.git.log(projectId, request),
    queryFn: ({ pageParam }) => ipc.git.log(projectId, { ...request, skip: pageParam }),
    initialPageParam: 0,
    getNextPageParam: (last, pages) =>
      search === "" && last.length === PAGE ? pages.length * PAGE : undefined,
  });
  const commits = useMemo(() => log.data?.pages.flat() ?? [], [log.data]);
  const scroller = useRef<HTMLDivElement>(null);
  // eslint-disable-next-line react-hooks/incompatible-library -- a virtualised list is not memoised by the compiler, as intended
  const virtual = useVirtualizer({
    count: commits.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => ROW,
    overscan: 10,
    initialRect: { width: 380, height: 600 },
  });
  const items = virtual.getVirtualItems();
  const lastIndex = items.at(-1)?.index ?? 0;
  useEffect(() => {
    if (lastIndex >= commits.length - 20 && log.hasNextPage && !log.isFetchingNextPage)
      void log.fetchNextPage();
  }, [lastIndex, commits.length, log]);
  const active = selected ?? commits[0]?.hash ?? null;

  const row = (c: GitCommit) => (
    <button
      type="button"
      role="option"
      aria-selected={c.hash === active}
      onClick={() => {
        setSelected(c.hash);
      }}
      className={cn(
        "hover:bg-surface-hover flex h-full w-full flex-col justify-center px-3 text-left",
        c.hash === active && "bg-accent/15",
      )}
    >
      <span className="flex items-center gap-1.5 text-sm">
        <span className="truncate">{c.subject}</span>
        {(c.refs ?? []).slice(0, 3).map((r) => (
          <Badge key={r} tone={r.startsWith("tag: ") ? "warning" : "info"}>
            {refLabel(r)}
          </Badge>
        ))}
      </span>
      <span className="text-faint truncate text-xs">
        {c.authorName} · <RelativeTime date={c.authorTime} /> ·{" "}
        <span className="font-mono">{c.hash.slice(0, 7)}</span>
      </span>
    </button>
  );

  return (
    <div className="flex h-full min-h-0">
      <div className="border-border flex w-96 shrink-0 flex-col border-r">
        <div className="flex flex-col gap-2 p-2">
          <SearchInput
            value={input}
            onValueChange={setInput}
            placeholder={t("git:history.search")}
            aria-label={t("git:history.search")}
          />
          <div className="flex items-center gap-2">
            <SegmentedControl
              size="xs"
              label={t("git:history.scope")}
              value={scope}
              onValueChange={setScope}
              options={[
                { value: "branch", label: t("git:history.currentBranch") },
                { value: "all", label: t("git:history.allBranches") },
              ]}
            />
            {path !== "" && (
              <Badge className="min-w-0 gap-1 pr-0.5">
                <span className="truncate">{t("git:history.fileFilter", { path })}</span>
                <IconButton
                  size="xs"
                  icon={X}
                  tooltip={false}
                  label={t("git:history.clearFile")}
                  onClick={onClearPath}
                  className="size-4"
                />
              </Badge>
            )}
          </div>
        </div>
        <div
          ref={scroller}
          role="listbox"
          aria-label={t("git:history.label")}
          className="min-h-0 flex-1 overflow-auto"
        >
          {log.isPending ? (
            <Skeleton className="m-3 h-8" />
          ) : log.isError ? (
            <ErrorState error={log.error} onRetry={() => void log.refetch()} />
          ) : commits.length === 0 ? (
            <EmptyState
              icon={History}
              title={search === "" ? t("git:history.empty") : t("git:history.noResult")}
            />
          ) : (
            <div style={{ height: virtual.getTotalSize() }} className="relative">
              {items.map((item) => {
                const c = commits[item.index];
                return (
                  c && (
                    <div
                      key={c.hash}
                      className="absolute inset-x-0"
                      style={{ top: item.start, height: item.size }}
                    >
                      {row(c)}
                    </div>
                  )
                );
              })}
            </div>
          )}
        </div>
      </div>
      <div className="min-w-0 flex-1">
        {active && <CommitDetail key={active} projectId={projectId} hash={active} />}
      </div>
    </div>
  );
}
