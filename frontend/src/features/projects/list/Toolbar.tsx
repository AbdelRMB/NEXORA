import { useQuery } from "@tanstack/react-query";
import {
  Bookmark,
  BookmarkPlus,
  Filter,
  LayoutGrid,
  List,
  SortAsc,
  SortDesc,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc, type ProjectSummary } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  Button,
  Dialog,
  DropdownMenu,
  Field,
  IconButton,
  Input,
  type MenuEntry,
  SearchInput,
  SegmentedControl,
  Select,
  techName,
} from "@/shared/ui";

import { useTags } from "../actions/commands";
import {
  activeFilters,
  type Criteria,
  type GitFilter,
  type GroupKey,
  type SortKey,
  type StatusView,
} from "../catalog";
import { useProjectList } from "../list-store";

/** Debounce of the search field. */
const SEARCH_DELAY_MS = 80;

const SORTS: readonly SortKey[] = ["name", "opened", "modified", "discovered", "language", "git"];
const GROUPS: readonly GroupKey[] = [
  "none",
  "language",
  "tag",
  "volume",
  "parent",
  "owner",
  "status",
];
const VIEWS: readonly StatusView[] = ["default", "missing", "archived", "hidden"];
const GIT_FILTERS: readonly GitFilter[] = ["modified", "ahead", "behind", "conflicts", "clean"];

function toggle<T>(list: readonly T[], value: T, on: boolean): T[] {
  return on ? [...list.filter((v) => v !== value), value] : list.filter((v) => v !== value);
}

/** The search field, debounced. */
function Search() {
  const { t } = useTranslation();
  const text = useProjectList((s) => s.criteria.text);
  const setCriteria = useProjectList((s) => s.setCriteria);
  const [draft, setDraft] = useState(text);
  useEffect(() => {
    const timer = setTimeout(() => {
      if (draft !== useProjectList.getState().criteria.text) setCriteria({ text: draft });
    }, SEARCH_DELAY_MS);
    return () => {
      clearTimeout(timer);
    };
  }, [draft, setCriteria]);
  return (
    <SearchInput
      value={draft}
      onValueChange={setDraft}
      placeholder={t("projects:toolbar.search")}
      aria-label={t("projects:toolbar.search")}
      className="w-72"
    />
  );
}

/** The filters menu: every facet of the catalogue. */
function Filters({ projects }: { projects: readonly ProjectSummary[] }) {
  const { t } = useTranslation();
  const criteria = useProjectList((s) => s.criteria);
  const setCriteria = useProjectList((s) => s.setCriteria);
  const clearFilters = useProjectList((s) => s.clearFilters);
  const tags = useTags();
  const volumes = useQuery({
    queryKey: queryKeys.discovery.volumes(),
    queryFn: ipc.discovery.volumes,
  });
  const languages = [...new Set(projects.map((p) => p.language).filter(Boolean))].sort();
  const technologies = [...new Set(projects.flatMap((p) => p.technologies ?? []))].sort();
  const count = activeFilters(criteria);

  const checkbox = (
    id: string,
    label: string,
    checked: boolean,
    onChange: (checked: boolean) => void,
  ): MenuEntry => ({ kind: "checkbox", id, label, checked, onCheckedChange: onChange });
  const items: MenuEntry[] = [
    checkbox("favorites", t("projects:filters.favorites"), criteria.favorites, (v) => {
      setCriteria({ favorites: v });
    }),
    checkbox("recent", t("projects:filters.recent"), criteria.recent, (v) => {
      setCriteria({ recent: v });
    }),
    {
      kind: "sub",
      id: "github",
      label: t("projects:filters.github"),
      items: (["yes", "no"] as const).map((v) =>
        checkbox(`github-${v}`, t(`projects:filters.github_${v}`), criteria.github === v, (on) => {
          setCriteria({ github: on ? v : "any" });
        }),
      ),
    },
    {
      kind: "sub",
      id: "git",
      label: t("projects:filters.git"),
      items: GIT_FILTERS.map((g) =>
        checkbox(`git-${g}`, t(`projects:gitFilter.${g}`), criteria.git.includes(g), (on) => {
          setCriteria({ git: toggle(criteria.git, g, on) });
        }),
      ),
    },
  ];
  const sub = (id: string, label: string, entries: MenuEntry[]) => {
    if (entries.length > 0) items.push({ kind: "sub", id, label, items: entries });
  };
  sub(
    "tags",
    t("projects:filters.tags"),
    (tags.data ?? []).map((tag) =>
      checkbox(`tag-${tag.id}`, tag.name, criteria.tags.includes(tag.id), (on) => {
        setCriteria({ tags: toggle(criteria.tags, tag.id, on) });
      }),
    ),
  );
  sub(
    "languages",
    t("projects:filters.languages"),
    languages.map((l) =>
      checkbox(`lang-${l}`, techName(l), criteria.languages.includes(l), (on) => {
        setCriteria({ languages: toggle(criteria.languages, l, on) });
      }),
    ),
  );
  sub(
    "technologies",
    t("projects:filters.technologies"),
    technologies.map((tech) =>
      checkbox(`tech-${tech}`, techName(tech), criteria.technologies.includes(tech), (on) => {
        setCriteria({ technologies: toggle(criteria.technologies, tech, on) });
      }),
    ),
  );
  sub(
    "volumes",
    t("projects:filters.volumes"),
    (volumes.data ?? []).map((v) =>
      checkbox(
        `vol-${v.id}`,
        v.label ? `${v.root} ${v.label}` : v.root,
        criteria.volumes.includes(v.id),
        (on) => {
          setCriteria({ volumes: toggle(criteria.volumes, v.id, on) });
        },
      ),
    ),
  );
  if (count > 0) {
    items.push({ kind: "separator", id: "sep" });
    items.push({
      kind: "item",
      id: "clear",
      icon: X,
      label: t("projects:filters.clear"),
      onSelect: clearFilters,
    });
  }
  return (
    <DropdownMenu
      trigger={
        <Button size="xs" variant="secondary" icon={Filter}>
          {t("projects:filters.label")}
          {count > 0 && <Badge tone="accent">{count}</Badge>}
        </Button>
      }
      items={items}
    />
  );
}

/** Saved views: apply, save the current one, delete. */
function Views() {
  const { t } = useTranslation();
  const views = useProjectList((s) => s.views);
  const applyView = useProjectList((s) => s.applyView);
  const deleteView = useProjectList((s) => s.deleteView);
  const saveView = useProjectList((s) => s.saveView);
  const [saving, setSaving] = useState(false);
  const [name, setName] = useState("");
  const items: MenuEntry[] = views.flatMap((v): MenuEntry[] => [
    {
      kind: "item",
      id: `apply-${v.id}`,
      icon: Bookmark,
      label: v.name,
      onSelect: () => {
        applyView(v.id);
      },
    },
  ]);
  if (views.length > 0) {
    items.push({ kind: "separator", id: "sep" });
    items.push({
      kind: "sub",
      id: "delete",
      icon: Trash2,
      label: t("projects:views.delete"),
      items: views.map((v) => ({
        kind: "item",
        id: `delete-${v.id}`,
        label: v.name,
        onSelect: () => {
          deleteView(v.id);
        },
      })),
    });
  }
  items.push({
    kind: "item",
    id: "save",
    icon: BookmarkPlus,
    label: t("projects:views.save"),
    onSelect: () => {
      setSaving(true);
    },
  });
  return (
    <>
      <DropdownMenu
        trigger={
          <Button size="xs" variant="ghost" icon={Bookmark}>
            {t("projects:views.label")}
          </Button>
        }
        items={items}
      />
      <Dialog
        open={saving}
        onOpenChange={setSaving}
        size="sm"
        title={t("projects:views.saveTitle")}
        description={t("projects:views.saveDescription")}
        footer={
          <Button
            variant="primary"
            type="submit"
            form="nexora-save-view"
            disabled={name.trim() === ""}
          >
            {t("projects:views.saveConfirm")}
          </Button>
        }
      >
        <form
          id="nexora-save-view"
          onSubmit={(event) => {
            event.preventDefault();
            if (name.trim() === "") return;
            saveView(name);
            setName("");
            setSaving(false);
          }}
        >
          <Field label={t("projects:views.name")}>
            {(props) => (
              <Input
                {...props}
                autoFocus
                maxLength={60}
                value={name}
                onChange={(event) => {
                  setName(event.target.value);
                }}
              />
            )}
          </Field>
        </form>
      </Dialog>
    </>
  );
}

/** Search, status view, filters, sort, group, layout and saved views. */
export function Toolbar({
  projects,
  total,
}: {
  projects: readonly ProjectSummary[];
  total: number;
}) {
  const { t } = useTranslation();
  const view = useProjectList((s) => s.criteria.view);
  const setCriteria = useProjectList((s) => s.setCriteria);
  const sort = useProjectList((s) => s.sort);
  const setSort = useProjectList((s) => s.setSort);
  const group = useProjectList((s) => s.group);
  const setGroup = useProjectList((s) => s.setGroup);
  const layout = useProjectList((s) => s.layout);
  const setLayout = useProjectList((s) => s.setLayout);
  const criteria: Criteria = useProjectList((s) => s.criteria);

  return (
    <div className="flex flex-wrap items-center gap-2 px-4 py-2">
      <Search />
      <SegmentedControl
        size="xs"
        label={t("projects:filters.view")}
        value={view}
        onValueChange={(v) => {
          setCriteria({ view: v });
        }}
        options={VIEWS.map((value) => ({ value, label: t(`projects:views.${value}`) }))}
      />
      <Filters projects={projects} />
      <span className="text-faint text-xs tabular-nums" role="status">
        {criteria.text || activeFilters(criteria) > 0
          ? t("projects:countFiltered", { count: total })
          : t("projects:count", { count: total })}
      </span>
      <span className="flex-1" />
      <Views />
      <Select
        label={t("projects:sort.label")}
        value={sort.key}
        onValueChange={(key) => {
          setSort({ ...sort, key });
        }}
        options={SORTS.map((value) => ({ value, label: t(`projects:sort.${value}`) }))}
        className="w-44"
      />
      <IconButton
        size="xs"
        icon={sort.descending ? SortDesc : SortAsc}
        label={sort.descending ? t("projects:sort.descending") : t("projects:sort.ascending")}
        onClick={() => {
          setSort({ ...sort, descending: !sort.descending });
        }}
      />
      <Select
        label={t("projects:group.label")}
        value={group}
        onValueChange={setGroup}
        options={GROUPS.map((value) => ({ value, label: t(`projects:group.${value}`) }))}
        className="w-44"
      />
      <SegmentedControl
        size="xs"
        label={t("projects:layout.label")}
        value={layout}
        onValueChange={setLayout}
        options={[
          { value: "list", label: t("projects:layout.list"), icon: List },
          { value: "grid", label: t("projects:layout.grid"), icon: LayoutGrid },
        ]}
      />
    </div>
  );
}
