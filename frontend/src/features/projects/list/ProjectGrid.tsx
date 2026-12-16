import { useTranslation } from "react-i18next";

import type { ProjectSummary } from "@/shared/lib/ipc";
import { Badge, cn, ContextMenu, TechIcon, techName } from "@/shared/ui";

import { useProjectMenu } from "../actions/menu";
import type { Row } from "../catalog";
import { shortPath } from "../path";
import { FavoriteToggle, GitStateCell } from "./cells";
import { Highlight } from "./Highlight";
import { ProjectActions } from "./ProjectActions";

/** Cards of the projects; Enter or a double click opens one. */
export function ProjectGrid({
  rows,
  selection,
  onSelectionChange,
  onOpen,
  onKey,
}: {
  rows: readonly Row[];
  selection: ReadonlySet<string>;
  onSelectionChange: (selection: Set<string>) => void;
  onOpen: (project: ProjectSummary) => void;
  onKey: (project: ProjectSummary, event: React.KeyboardEvent) => boolean;
}) {
  const { t } = useTranslation();
  const menu = useProjectMenu();
  const selected = (id: string) => selection.has(id);
  const menuFor = (project: ProjectSummary) =>
    menu(
      selected(project.id) ? rows.map((r) => r.project).filter((p) => selected(p.id)) : [project],
    );
  return (
    <ul
      aria-label={t("projects:label")}
      className="grid flex-1 auto-rows-min grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-3 overflow-auto px-4 pb-4"
    >
      {rows.map(({ project, match }) => (
        <li key={project.id}>
          <ContextMenu items={menuFor(project)}>
            <div
              role="button"
              tabIndex={0}
              aria-pressed={selected(project.id)}
              aria-label={project.title}
              onClick={(event) => {
                const next = new Set(event.ctrlKey || event.metaKey ? selection : []);
                if (next.has(project.id)) next.delete(project.id);
                else next.add(project.id);
                onSelectionChange(next);
              }}
              onDoubleClick={() => {
                onOpen(project);
              }}
              onKeyDown={(event) => {
                if (onKey(project, event)) {
                  event.preventDefault();
                } else if (event.key === "Enter") {
                  onOpen(project);
                }
              }}
              onContextMenu={() => {
                if (!selected(project.id)) onSelectionChange(new Set([project.id]));
              }}
              className={cn(
                "border-border bg-bg-subtle hover:bg-surface-hover focus-visible:ring-accent flex h-32 cursor-default flex-col gap-2 rounded-lg border p-3 outline-none focus-visible:ring-2",
                selected(project.id) && "border-accent bg-accent-subtle",
              )}
            >
              <div className="flex items-center gap-2">
                {project.language ? (
                  <TechIcon technology={project.language} size="sm" />
                ) : (
                  <span className="size-4" />
                )}
                <span className="min-w-0 flex-1 truncate font-medium">
                  <Highlight text={project.title} indices={match.title} />
                </span>
                <FavoriteToggle project={project} />
                <ProjectActions project={project} />
              </div>
              <span
                className="text-faint truncate font-mono text-xs"
                title={project.path}
                data-selectable
              >
                {shortPath(project.path)}
              </span>
              <div className="mt-auto flex min-w-0 items-center gap-1.5">
                {project.status !== "active" && (
                  <Badge tone="warning">{t(`projects:status.${project.status}`)}</Badge>
                )}
                {project.language && (
                  <span className="text-muted truncate text-xs">{techName(project.language)}</span>
                )}
                <span className="flex-1" />
                <GitStateCell project={project} />
              </div>
            </div>
          </ContextMenu>
        </li>
      ))}
    </ul>
  );
}
