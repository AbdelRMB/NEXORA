import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Activity, Pause, Play, X } from "lucide-react";
import { Popover } from "radix-ui";
import { useTranslation } from "react-i18next";

import { ipc, type Job } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  cn,
  Icon,
  IconButton,
  POPOVER_CLASSES,
  ProgressBar,
  useAppErrorHandler,
} from "@/shared/ui";

type Action = "pause" | "resume" | "cancel";

function JobRow({ job }: { job: Job }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const control = useMutation({
    mutationFn: (action: Action) => ipc.jobs[action](job.id),
    onError,
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.jobs.all }),
  });
  const paused = job.state === "paused";
  const kind = t(`shell:jobs.kinds.${job.kind}`, { defaultValue: job.kind });
  return (
    <li className="flex flex-col gap-1.5 py-2">
      <div className="flex items-center gap-2">
        <span className="text-fg min-w-0 flex-1 truncate text-sm">{kind}</span>
        <span className="text-faint text-2xs">{t(`shell:jobs.states.${job.state}`)}</span>
        {(job.state === "running" || paused) && (
          <IconButton
            icon={paused ? Play : Pause}
            label={paused ? t("shell:jobs.resume") : t("shell:jobs.pause")}
            size="xs"
            disabled={control.isPending}
            onClick={() => {
              control.mutate(paused ? "resume" : "pause");
            }}
          />
        )}
        <IconButton
          icon={X}
          label={t("shell:jobs.cancel")}
          size="xs"
          disabled={control.isPending}
          onClick={() => {
            control.mutate("cancel");
          }}
        />
      </div>
      <ProgressBar
        value={job.total > 0 ? job.done : null}
        max={job.total > 0 ? job.total : 100}
        label={t("shell:jobs.progress", { kind })}
      />
    </li>
  );
}

/** Background jobs in the status bar, with a popover to pause or cancel. */
export function JobsIndicator() {
  const { t } = useTranslation();
  const { data: jobs = [] } = useQuery({ queryKey: queryKeys.jobs.all, queryFn: ipc.jobs.list });
  if (jobs.length === 0) return null;
  return (
    <Popover.Root>
      <Popover.Trigger
        className={cn(
          "text-muted hover:text-fg hover:bg-surface-hover flex h-full items-center gap-1.5 px-2",
          "focus-visible:outline-accent focus-visible:outline-2 focus-visible:-outline-offset-2",
        )}
      >
        <Icon icon={Activity} size="xs" />
        {t("shell:statusBar.tasks", { count: jobs.length })}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="top"
          align="start"
          sideOffset={4}
          aria-label={t("shell:jobs.title")}
          className={cn(POPOVER_CLASSES, "w-80 px-3 py-1")}
        >
          <ul className="divide-border divide-y">
            {jobs.map((job) => (
              <JobRow key={job.id} job={job} />
            ))}
          </ul>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
