import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import type { GitDiffLine, GitFileDiff, GitHunk } from "@/shared/lib/ipc";
import { cn, tokenStyle } from "@/shared/ui";
import { type CodeToken, highlight } from "@/shared/ui/highlight";

export type DiffMode = "unified" | "split";

type Line = GitDiffLine;

/** File extension used to pick the grammar. */
export function extensionOf(path: string): string {
  const base = path.slice(path.lastIndexOf("/") + 1);
  const dot = base.lastIndexOf(".");
  return dot > 0 ? base.slice(dot + 1) : base.toLowerCase();
}

/** Highlights the lines of a hunk together; null while loading or unknown. */
function useTokens(lines: readonly Line[], language: string): CodeToken[][] | null {
  const code = useMemo(() => lines.map((l) => l.text).join("\n"), [lines]);
  const [tokens, setTokens] = useState<{ code: string; tokens: CodeToken[][] | null } | null>(null);
  useEffect(() => {
    let alive = true;
    void highlight(code, language).then((result) => {
      if (alive) setTokens({ code, tokens: result });
    });
    return () => {
      alive = false;
    };
  }, [code, language]);
  return tokens?.code === code ? tokens.tokens : null;
}

function Code({ text, tokens }: { text: string; tokens: CodeToken[] | undefined }) {
  if (!tokens) return <>{text}</>;
  return (
    <>
      {tokens.map((token, i) => (
        // Tokens of a line never move: the index is stable.
        <span key={i} style={tokenStyle(token)}>
          {token.content}
        </span>
      ))}
    </>
  );
}

const ROW: Record<string, string> = {
  context: "",
  added: "bg-success/10",
  deleted: "bg-danger/10",
};
const SIGN: Record<string, string> = { context: " ", added: "+", deleted: "-" };

function Number({ n }: { n: number }) {
  return (
    <span className="text-faint w-10 shrink-0 pr-2 text-right select-none">{n > 0 ? n : ""}</span>
  );
}

function Hunk({ hunk, language, mode }: { hunk: GitHunk; language: string; mode: DiffMode }) {
  const { t } = useTranslation();
  const lines = hunk.lines ?? [];
  const tokens = useTokens(lines, language);
  const eof = (l: Line) =>
    l.noNewline ? (
      <span className="text-faint ml-2 text-xs select-none">{t("git:diff.noNewline")}</span>
    ) : null;
  if (mode === "unified") {
    return (
      <div role="rowgroup">
        <div className="bg-surface text-muted px-2 py-0.5 font-mono text-xs">{hunk.header}</div>
        {lines.map((line, i) => (
          <div
            // Lines of a hunk are fixed: the index is their identity.
            key={i}
            role="row"
            data-kind={line.kind}
            className={cn("flex font-mono text-xs leading-5 whitespace-pre", ROW[line.kind])}
          >
            <Number n={line.old} />
            <Number n={line.new} />
            <span className="text-faint w-4 shrink-0 select-none">{SIGN[line.kind]}</span>
            <span className="min-w-0 flex-1">
              <Code text={line.text} tokens={tokens?.[i]} />
              {eof(line)}
            </span>
          </div>
        ))}
      </div>
    );
  }
  // Side by side: deleted lines face the added lines that follow them.
  const rows: { left?: number; right?: number }[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (line?.kind === "context") {
      rows.push({ left: i, right: i });
      i++;
      continue;
    }
    const deleted: number[] = [];
    const added: number[] = [];
    while (lines[i]?.kind === "deleted") deleted.push(i++);
    while (lines[i]?.kind === "added") added.push(i++);
    for (let k = 0; k < Math.max(deleted.length, added.length); k++) {
      rows.push({
        ...(deleted[k] === undefined ? {} : { left: deleted[k] }),
        ...(added[k] === undefined ? {} : { right: added[k] }),
      });
    }
  }
  const cell = (index: number | undefined, side: "old" | "new") => {
    const line = index === undefined ? undefined : lines[index];
    if (!line) return <div className="bg-surface/50 min-w-0 flex-1" />;
    return (
      <div className={cn("flex min-w-0 flex-1", ROW[line.kind])}>
        <Number n={side === "old" ? line.old : line.new} />
        <span className="min-w-0 flex-1 overflow-hidden">
          <Code text={line.text} tokens={index === undefined ? undefined : tokens?.[index]} />
          {eof(line)}
        </span>
      </div>
    );
  };
  return (
    <div role="rowgroup">
      <div className="bg-surface text-muted px-2 py-0.5 font-mono text-xs">{hunk.header}</div>
      {rows.map((row, k) => (
        <div key={k} role="row" className="flex font-mono text-xs leading-5 whitespace-pre">
          {cell(row.left, "old")}
          <div className="bg-border w-px shrink-0" />
          {cell(row.right, "new")}
        </div>
      ))}
    </div>
  );
}

/** The hunks of a file, or what replaces them (binary, mode change). */
export function FileDiffView({ file, mode }: { file: GitFileDiff; mode: DiffMode }) {
  const { t } = useTranslation();
  const language = extensionOf(file.path);
  const notes: string[] = [];
  if (file.status === "renamed" || file.status === "copied") {
    notes.push(
      t(`git:diff.${file.status}`, {
        from: file.oldPath,
        to: file.path,
        similarity: file.similarity,
      }),
    );
  }
  if (file.oldMode !== "" && file.newMode !== "" && file.oldMode !== file.newMode) {
    notes.push(t("git:diff.mode", { from: file.oldMode, to: file.newMode }));
  }
  return (
    <div
      className="flex flex-col"
      role="table"
      aria-label={t("git:diff.label", { path: file.path })}
    >
      {notes.map((note) => (
        <p
          key={note}
          className="text-muted border-border border-b px-3 py-1 text-xs"
          data-selectable
        >
          {note}
        </p>
      ))}
      {file.binary ? (
        <p className="text-muted p-3 text-sm">{t("git:diff.binary")}</p>
      ) : (file.hunks ?? []).length === 0 ? (
        notes.length === 0 && <p className="text-muted p-3 text-sm">{t("git:diff.empty")}</p>
      ) : (
        <div data-selectable className="nx-code min-w-0 overflow-x-auto">
          {(file.hunks ?? []).map((hunk) => (
            <Hunk
              key={hunk.header + String(hunk.oldStart)}
              hunk={hunk}
              language={language}
              mode={mode}
            />
          ))}
        </div>
      )}
    </div>
  );
}
