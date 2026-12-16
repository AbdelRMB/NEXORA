import { useQuery } from "@tanstack/react-query";
import { FileDiff } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { create } from "zustand";
import { persist } from "zustand/middleware";

import { useFormat } from "@/shared/i18n/format";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { Button, Checkbox, EmptyState, ErrorState, SegmentedControl, Skeleton } from "@/shared/ui";

import { type DiffMode, FileDiffView } from "./FileDiffView";

/** Display choices of the diffs, kept between sessions. */
export const useDiffPrefs = create<{
  mode: DiffMode;
  ignoreWhitespace: boolean;
  setMode: (mode: DiffMode) => void;
  setIgnoreWhitespace: (on: boolean) => void;
}>()(
  persist(
    (set) => ({
      mode: "unified",
      ignoreWhitespace: false,
      setMode: (mode) => {
        set({ mode });
      },
      setIgnoreWhitespace: (ignoreWhitespace) => {
        set({ ignoreWhitespace });
      },
    }),
    { name: "nexora.git.diff" },
  ),
);

/** Which side of a changed file is shown. */
export type DiffSide = "unstaged" | "staged" | "untracked";

const IMAGE = /\.(png|jpe?g|gif|webp|bmp|ico|avif)$/i;

function ImagePreview({
  projectId,
  path,
  staged,
}: {
  projectId: string;
  path: string;
  staged: boolean;
}) {
  const { t } = useTranslation();
  const images = useQuery({
    queryKey: queryKeys.git.images(projectId, path, staged),
    queryFn: () => ipc.git.images(projectId, path, staged),
  });
  if (!images.data) return null;
  const side = (src: string, label: string) => (
    <figure className="flex min-w-0 flex-1 flex-col items-center gap-1">
      <figcaption className="text-muted text-xs">{label}</figcaption>
      {src === "" ? (
        <span className="text-faint text-xs">{t("git:diff.noImage")}</span>
      ) : (
        <img
          src={src}
          alt={label}
          className="border-border max-h-80 max-w-full rounded border object-contain"
        />
      )}
    </figure>
  );
  return (
    <div className="flex gap-4 p-3">
      {side(images.data.before, t("git:diff.before"))}
      {side(images.data.after, t("git:diff.after"))}
    </div>
  );
}

/** Options shared by every diff: layout and whitespace. */
export function DiffOptions() {
  const { t } = useTranslation();
  const prefs = useDiffPrefs();
  return (
    <div className="flex items-center gap-3">
      <SegmentedControl
        label={t("git:diff.layout")}
        value={prefs.mode}
        onValueChange={prefs.setMode}
        options={[
          { value: "unified", label: t("git:diff.unified") },
          { value: "split", label: t("git:diff.split") },
        ]}
      />
      <Checkbox
        checked={prefs.ignoreWhitespace}
        onCheckedChange={prefs.setIgnoreWhitespace}
        label={t("git:diff.ignoreWhitespace")}
      />
    </div>
  );
}

/** The diff of a changed file of the working tree or the index. */
export function ChangeDiff({
  projectId,
  path,
  side,
}: {
  projectId: string;
  path: string;
  side: DiffSide;
}) {
  const { t } = useTranslation();
  const format = useFormat();
  const prefs = useDiffPrefs();
  const [full, setFull] = useState<string | null>(null);
  const request = { path, side, ignoreWhitespace: prefs.ignoreWhitespace, full: full === path };
  const diff = useQuery({
    queryKey: queryKeys.git.diff(projectId, request),
    queryFn: () => ipc.git.diff(projectId, request),
  });
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-border flex items-center gap-3 border-b px-3 py-1.5">
        <span className="min-w-0 flex-1 truncate font-mono text-xs" title={path} data-selectable>
          {path}
        </span>
        <DiffOptions />
      </div>
      <div className="min-h-0 flex-1 overflow-auto">
        {diff.isPending ? (
          <div className="flex flex-col gap-1 p-3">
            <Skeleton className="h-4" />
            <Skeleton className="h-4 w-2/3" />
          </div>
        ) : diff.isError ? (
          <ErrorState error={diff.error} onRetry={() => void diff.refetch()} />
        ) : diff.data.tooLarge ? (
          <EmptyState
            icon={FileDiff}
            title={t("git:diff.tooLarge", { size: format.bytes(diff.data.size) })}
            action={
              <Button
                variant="secondary"
                onClick={() => {
                  setFull(path);
                }}
              >
                {t("git:diff.showAnyway")}
              </Button>
            }
          />
        ) : (
          <>
            {diff.data.file.binary && IMAGE.test(path) && (
              <ImagePreview projectId={projectId} path={path} staged={side === "staged"} />
            )}
            <FileDiffView file={diff.data.file} mode={prefs.mode} />
          </>
        )}
      </div>
    </div>
  );
}
