import { useQuery } from "@tanstack/react-query";
import { ArrowDown, ArrowUp, Construction, ExternalLink, SquareTerminal } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@/shared/i18n/format";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { Badge, Button, EmptyState, Icon, TechIcon, techName } from "@/shared/ui";

import { useProjectCommands } from "../actions/commands";
import { GitStateCell } from "../list/cells";
import { useCurrentProject } from "./context";

function Card({
  title,
  children,
  wide = false,
}: {
  title: string;
  children: ReactNode;
  wide?: boolean;
}) {
  return (
    <section
      className={`border-border bg-bg-subtle flex flex-col gap-2 rounded-lg border p-3 ${wide ? "md:col-span-2" : ""}`}
    >
      <h2 className="text-muted text-xs font-semibold tracking-normal">{title}</h2>
      {children}
    </section>
  );
}

/** Module not delivered yet: what will come in the tab. */
function Soon({ module }: { module: string }) {
  const { t } = useTranslation();
  return (
    <p className="text-faint text-xs">
      {t("views:project.soonShort", { module: t(`views:project.${module}`) })}
    </p>
  );
}

/** Overview: description, notes, technologies, Git and GitHub, activity. */
export function ProjectOverview() {
  const { t } = useTranslation();
  const format = useFormat();
  const project = useCurrentProject();
  const summary = project.summary;
  const activity = useQuery({
    queryKey: queryKeys.projects.activity(summary.id),
    queryFn: () => ipc.projects.activity(summary.id),
  });
  const git = summary.git;
  const remote = summary.remote;
  return (
    <div className="grid grid-cols-1 gap-3 p-4 md:grid-cols-2">
      <Card title={t("views:project.about")} wide>
        {project.description ? (
          <p className="text-sm whitespace-pre-wrap" data-selectable>
            {project.description}
          </p>
        ) : (
          <p className="text-faint text-xs">{t("views:project.noDescription")}</p>
        )}
        {project.notes && (
          <p
            className="border-border text-muted border-l-2 pl-2 text-sm whitespace-pre-wrap"
            data-selectable
          >
            {project.notes}
          </p>
        )}
      </Card>
      <Card title={t("views:project.technologies")}>
        {summary.language && (
          <span className="flex items-center gap-1.5 text-sm">
            <TechIcon technology={summary.language} size="sm" />
            {t("views:project.language", { language: techName(summary.language) })}
          </span>
        )}
        <div className="flex flex-wrap gap-1">
          {(summary.technologies ?? []).map((tech) => (
            <Badge key={tech}>{techName(tech)}</Badge>
          ))}
          {(summary.technologies ?? []).length === 0 && (
            <span className="text-faint text-xs">{t("views:project.noTechnology")}</span>
          )}
        </div>
        {summary.workspace && (summary.workspace.modules ?? []).length > 0 && (
          <p className="text-muted text-xs" data-selectable>
            {t("projects:workspace", {
              kind: techName(summary.workspace.kind),
              count: summary.workspace.modules?.length ?? 0,
            })}
            {" · "}
            {(summary.workspace.modules ?? []).join(", ")}
          </p>
        )}
      </Card>
      <Card title={t("views:project.git")}>
        {git ? (
          <>
            <div className="flex items-center gap-2 text-sm" data-selectable>
              <span className="font-mono">{git.branch || t("projects:git.detached")}</span>
              <GitStateCell project={summary} />
            </div>
            {git.hasAheadBehind && (
              <p className="text-muted flex items-center gap-2 text-xs">
                <span className="flex items-center gap-0.5">
                  <Icon icon={ArrowUp} size="xs" />
                  {t("views:project.ahead", { count: git.ahead })}
                </span>
                <span className="flex items-center gap-0.5">
                  <Icon icon={ArrowDown} size="xs" />
                  {t("views:project.behind", { count: git.behind })}
                </span>
              </p>
            )}
          </>
        ) : (
          <p className="text-faint text-xs">{t("views:project.notGit")}</p>
        )}
      </Card>
      <Card title={t("views:project.github")}>
        {remote?.github ? (
          <>
            <p className="text-sm" data-selectable>
              {remote.owner}/{remote.repo}
            </p>
            {remote.clones > 1 && (
              <p className="text-muted text-xs">{t("projects:clones", { count: remote.clones })}</p>
            )}
            <Button
              size="xs"
              variant="secondary"
              icon={ExternalLink}
              className="self-start"
              onClick={() => {
                void ipc.browser.openURL(`https://github.com/${remote.owner}/${remote.repo}`);
              }}
            >
              {t("views:project.openOnGitHub")}
            </Button>
          </>
        ) : (
          <p className="text-faint text-xs">{t("projects:notOnGitHub")}</p>
        )}
      </Card>
      <Card title={t("views:project.tasks")}>
        <Soon module="tasks" />
      </Card>
      <Card title={t("views:project.notes")}>
        <Soon module="notes" />
      </Card>
      <Card title={t("views:project.activity")} wide>
        {(activity.data ?? []).length === 0 ? (
          <p className="text-faint text-xs">{t("views:project.noActivity")}</p>
        ) : (
          <ul className="flex flex-col gap-1 text-sm">
            {(activity.data ?? []).map((a) => (
              <li key={a.id} className="flex items-center gap-2">
                <span className="flex-1">
                  {t(`views:project.activityKinds.${a.kind}`, {
                    target: a.params?.target ?? "",
                    editor: a.params?.editor ?? "",
                    shell: a.params?.shell ?? "",
                    subject: a.params?.subject ?? "",
                  })}
                </span>
                <span className="text-faint text-xs">{format.relative(a.occurredAt)}</span>
              </li>
            ))}
          </ul>
        )}
      </Card>
    </div>
  );
}

/** A tab whose module is not delivered yet. */
export function ComingSoonTab({ module }: { module: string }) {
  const { t } = useTranslation();
  const name = t(`views:project.${module}`);
  return (
    <EmptyState
      icon={Construction}
      title={t("views:project.soonTitle", { module: name })}
      description={t(`views:project.soon.${module}`)}
      className="h-full"
    />
  );
}

/** Terminals of the project: one terminal for now. */
export function ProjectTerminalsTab() {
  const { t } = useTranslation();
  const project = useCurrentProject();
  const commands = useProjectCommands();
  return (
    <EmptyState
      icon={SquareTerminal}
      title={t("views:project.terminalsTitle")}
      description={t("views:project.terminalsDescription")}
      action={
        <Button
          variant="primary"
          icon={SquareTerminal}
          onClick={() => {
            commands.terminal(project.summary);
          }}
        >
          {t("projects:terminal.action")}
        </Button>
      }
      className="h-full"
    />
  );
}
