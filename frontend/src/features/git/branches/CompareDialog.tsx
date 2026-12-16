import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { cn, Dialog, ErrorState, RelativeTime, Skeleton } from "@/shared/ui";

import { useDiffPrefs } from "../diff/ChangeDiff";
import { FileDiffView } from "../diff/FileDiffView";

/** What head has that base has not: commits and files. */
export function CompareDialog({
  projectId,
  base,
  head,
  onClose,
}: {
  projectId: string;
  base: string;
  head: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const mode = useDiffPrefs((s) => s.mode);
  const [file, setFile] = useState(0);
  const cmp = useQuery({
    queryKey: ["git", "project", projectId, "compare", base, head],
    queryFn: () => ipc.git.compareBranches(projectId, base, head),
  });
  const files = cmp.data?.files ?? [];
  const current = files[Math.min(file, files.length - 1)];
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      size="lg"
      title={t("git:compare.title", { head, base })}
      description={
        cmp.data
          ? t("git:compare.summary", { ahead: cmp.data.ahead, behind: cmp.data.behind, head, base })
          : undefined
      }
    >
      {cmp.isPending ? (
        <Skeleton className="h-40" />
      ) : cmp.isError ? (
        <ErrorState error={cmp.error} onRetry={() => void cmp.refetch()} />
      ) : (
        <div className="flex max-h-[60vh] min-h-0 flex-col gap-3">
          <section>
            <h3 className="text-muted mb-1 text-xs font-semibold">{t("git:compare.commits")}</h3>
            <ul className="max-h-32 overflow-auto text-sm">
              {(cmp.data.commits ?? []).map((c) => (
                <li key={c.hash} className="flex items-center gap-2">
                  <span className="text-faint font-mono text-xs">{c.hash.slice(0, 7)}</span>
                  <span className="min-w-0 flex-1 truncate">{c.subject}</span>
                  <span className="text-faint text-xs">
                    <RelativeTime date={c.authorTime} />
                  </span>
                </li>
              ))}
              {(cmp.data.commits ?? []).length === 0 && (
                <li className="text-faint text-xs">{t("git:compare.noCommit")}</li>
              )}
            </ul>
          </section>
          <section className="flex min-h-0 flex-1 gap-2">
            <ul
              aria-label={t("git:history.files")}
              className="border-border w-56 shrink-0 overflow-auto border-r"
            >
              {files.map((f, i) => (
                <li key={f.path}>
                  <button
                    type="button"
                    onClick={() => {
                      setFile(i);
                    }}
                    className={cn(
                      "hover:bg-surface-hover w-full truncate px-2 py-1 text-left text-xs",
                      i === file && "bg-accent/15",
                    )}
                  >
                    {f.path}
                  </button>
                </li>
              ))}
            </ul>
            <div className="min-w-0 flex-1 overflow-auto">
              {current && <FileDiffView file={current} mode={mode} />}
            </div>
          </section>
        </div>
      )}
    </Dialog>
  );
}
