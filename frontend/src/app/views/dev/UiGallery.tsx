import { Copy, File, Folder, Inbox, Palette, Pencil, Plus, Trash2 } from "lucide-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

import { AppError } from "@/shared/lib/errors";
import {
  Avatar,
  Badge,
  Button,
  Checkbox,
  CodeBlock,
  type Column,
  Combobox,
  ConfirmDialog,
  ContextMenu,
  DataList,
  Dialog,
  DropdownMenu,
  EmptyState,
  ErrorState,
  Field,
  IconButton,
  Input,
  KbdSequence,
  MultiSelect,
  NumberInput,
  ProgressBar,
  RadioGroup,
  RelativeTime,
  SearchInput,
  SegmentedControl,
  Select,
  Skeleton,
  Slider,
  Spinner,
  StatusDot,
  Switch,
  TabBar,
  Tabs,
  Tag,
  Textarea,
  toast,
  Tooltip,
  type TreeNode,
  TreeView,
  ViewHeader,
} from "@/shared/ui";

const SAMPLE_CODE = `package main

import "fmt"

// main prints a greeting.
func main() {
	fmt.Println("Hello, NEXORA")
}
`;

function Block({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="border-border flex flex-col gap-2 border-b pb-4">
      <h3 className="text-faint text-xs font-semibold">{title}</h3>
      <div className="flex flex-wrap items-center gap-2">{children}</div>
    </section>
  );
}

interface SampleRow {
  id: string;
  name: string;
  language: string;
  size: number;
}

const ROWS: SampleRow[] = Array.from({ length: 500 }, (_, i) => ({
  id: String(i),
  name: `project-${String(i).padStart(3, "0")}`,
  language: ["Go", "TypeScript", "Rust", "Python"][i % 4] ?? "Go",
  size: (i * 7919) % 100_000,
}));

/** Fixed at load time: Date.now() must not be called during rendering. */
const THREE_MINUTES_AGO = Date.now() - 3 * 60_000;
const THEMES = ["dark", "light"] as const;

const TREE: TreeNode[] = [
  { id: "src", label: "src", icon: Folder, hasChildren: true },
  { id: "readme", label: "README.md", icon: File },
];

function Showcase() {
  const { t } = useTranslation();
  const [text, setText] = useState("");
  const [search, setSearch] = useState("");
  const [count, setCount] = useState<number | null>(3);
  const [checked, setChecked] = useState(true);
  const [radio, setRadio] = useState<"a" | "b">("a");
  const [slider, setSlider] = useState(40);
  const [segment, setSegment] = useState<"list" | "grid">("list");
  const [select, setSelect] = useState<string | undefined>("go");
  const [multi, setMulti] = useState<string[]>(["go"]);
  const [tab, setTab] = useState("one");
  const [openTabs, setOpenTabs] = useState(["main.go", "app.tsx", "README.md"]);
  const [activeTab, setActiveTab] = useState("main.go");
  const [dialog, setDialog] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [selection, setSelection] = useState<Set<string>>(new Set());
  const languages = [
    { value: "go", label: "Go" },
    { value: "ts", label: "TypeScript" },
    { value: "rust", label: "Rust" },
  ];
  const columns: Column<SampleRow>[] = [
    {
      id: "name",
      header: t("dev:gallery.columnName"),
      width: 180,
      sortValue: (r) => r.name,
      cell: (r) => r.name,
    },
    {
      id: "language",
      header: t("dev:gallery.columnLanguage"),
      width: 120,
      sortValue: (r) => r.language,
      cell: (r) => r.language,
    },
    {
      id: "size",
      header: t("dev:gallery.columnSize"),
      width: 100,
      align: "end",
      sortValue: (r) => r.size,
      cell: (r) => r.size,
    },
  ];
  return (
    <div className="flex flex-col gap-4">
      <Block title={t("dev:gallery.buttons")}>
        <Button variant="primary" icon={Plus}>
          {t("dev:gallery.primary")}
        </Button>
        <Button>{t("dev:gallery.secondary")}</Button>
        <Button variant="ghost">{t("dev:gallery.ghost")}</Button>
        <Button variant="danger" icon={Trash2}>
          {t("dev:gallery.danger")}
        </Button>
        <Button loading>{t("dev:gallery.loading")}</Button>
        <Button size="xs">{t("dev:gallery.small")}</Button>
        <IconButton icon={Copy} label={t("dev:gallery.copy")} shortcut="Mod+C" />
      </Block>
      <Block title={t("dev:gallery.inputs")}>
        <Input
          value={text}
          placeholder={t("dev:gallery.placeholder")}
          onChange={(e) => {
            setText(e.target.value);
          }}
          className="w-48"
        />
        <SearchInput
          value={search}
          onValueChange={setSearch}
          placeholder={t("dev:gallery.search")}
          className="w-48"
        />
        <NumberInput
          value={count}
          onValueChange={setCount}
          min={0}
          max={10}
          aria-label={t("dev:gallery.number")}
          className="w-28"
        />
        <Field
          label={t("dev:gallery.field")}
          description={t("dev:gallery.fieldDescription")}
          className="w-full"
        >
          {(props) => <Textarea {...props} rows={2} />}
        </Field>
      </Block>
      <Block title={t("dev:gallery.selects")}>
        <Select
          label={t("dev:gallery.language")}
          value={select}
          onValueChange={setSelect}
          options={languages}
          className="w-40"
        />
        <Combobox
          label={t("dev:gallery.language")}
          value={select}
          onValueChange={setSelect}
          options={languages}
          className="w-40"
        />
        <MultiSelect
          label={t("dev:gallery.language")}
          values={multi}
          onValuesChange={setMulti}
          options={languages}
          className="w-56"
        />
      </Block>
      <Block title={t("dev:gallery.choices")}>
        <Checkbox
          label={t("dev:gallery.checkbox")}
          checked={checked}
          onCheckedChange={setChecked}
        />
        <RadioGroup
          label={t("dev:gallery.radio")}
          value={radio}
          onValueChange={setRadio}
          options={[
            { value: "a", label: t("dev:gallery.optionA") },
            { value: "b", label: t("dev:gallery.optionB") },
          ]}
        />
        <div className="w-48">
          <Switch label={t("dev:gallery.switch")} checked={checked} onCheckedChange={setChecked} />
        </div>
        <div className="w-40">
          <Slider label={t("dev:gallery.slider")} value={slider} onValueChange={setSlider} />
        </div>
        <SegmentedControl
          label={t("dev:gallery.segmented")}
          value={segment}
          onValueChange={setSegment}
          options={[
            { value: "list", label: t("dev:gallery.list") },
            { value: "grid", label: t("dev:gallery.grid") },
          ]}
        />
      </Block>
      <Block title={t("dev:gallery.overlays")}>
        <Button
          onClick={() => {
            setDialog(true);
          }}
        >
          {t("dev:gallery.openDialog")}
        </Button>
        <Button
          variant="danger"
          onClick={() => {
            setConfirm(true);
          }}
        >
          {t("dev:gallery.openConfirm")}
        </Button>
        <DropdownMenu
          trigger={<Button>{t("dev:gallery.menu")}</Button>}
          items={[
            {
              kind: "item",
              id: "rename",
              label: t("dev:gallery.rename"),
              icon: Pencil,
              shortcut: "F2",
              onSelect: () => undefined,
            },
            {
              kind: "sub",
              id: "more",
              label: t("dev:gallery.more"),
              items: [
                {
                  kind: "item",
                  id: "copy",
                  label: t("dev:gallery.copy"),
                  onSelect: () => undefined,
                },
              ],
            },
            { kind: "separator", id: "sep" },
            {
              kind: "item",
              id: "delete",
              label: t("dev:gallery.delete"),
              icon: Trash2,
              danger: true,
              onSelect: () => undefined,
            },
          ]}
        />
        <ContextMenu
          items={[
            {
              kind: "item",
              id: "copy",
              label: t("dev:gallery.copy"),
              icon: Copy,
              onSelect: () => undefined,
            },
          ]}
        >
          <div className="border-border text-faint rounded-md border border-dashed px-3 py-1 text-xs">
            {t("dev:gallery.rightClick")}
          </div>
        </ContextMenu>
        <Tooltip content={t("dev:gallery.tooltip")} shortcut="Mod+K">
          <Button variant="ghost">{t("dev:gallery.hover")}</Button>
        </Tooltip>
        <Dialog
          open={dialog}
          onOpenChange={setDialog}
          title={t("dev:gallery.dialogTitle")}
          description={t("dev:gallery.dialogDescription")}
          footer={
            <Button
              variant="primary"
              onClick={() => {
                setDialog(false);
              }}
            >
              {t("dev:gallery.ok")}
            </Button>
          }
        >
          <Input
            aria-label={t("dev:gallery.placeholder")}
            placeholder={t("dev:gallery.placeholder")}
          />
        </Dialog>
        <ConfirmDialog
          open={confirm}
          onOpenChange={setConfirm}
          title={t("dev:gallery.confirmTitle")}
          consequences={[t("dev:gallery.consequence1"), t("dev:gallery.consequence2")]}
          confirmationText="feature/login"
          confirmLabel={t("dev:gallery.delete")}
          onConfirm={() => {
            toast.success(t("dev:gallery.deleted"));
          }}
        />
      </Block>
      <Block title={t("dev:gallery.toasts")}>
        <Button onClick={() => toast.success(t("dev:gallery.toastSuccess"))}>
          {t("dev:gallery.success")}
        </Button>
        <Button
          onClick={() =>
            toast.error(t("dev:gallery.toastError"), {
              description: t("dev:gallery.toastErrorDescription"),
            })
          }
        >
          {t("dev:gallery.error")}
        </Button>
        <Button
          onClick={() => {
            const handle = toast.progress(t("dev:gallery.toastProgress"));
            let value = 0;
            const timer = setInterval(() => {
              value += 20;
              handle.update(value);
              if (value >= 100) {
                clearInterval(timer);
                handle.done(t("dev:gallery.toastDone"));
              }
            }, 400);
          }}
        >
          {t("dev:gallery.progress")}
        </Button>
      </Block>
      <Block title={t("dev:gallery.display")}>
        <Badge>{3}</Badge>
        <Badge tone="accent">{12}</Badge>
        <Badge tone="danger">{t("dev:gallery.failed")}</Badge>
        <Tag color="#3fb950">{t("dev:gallery.tag")}</Tag>
        <Avatar name="Ada Lovelace" />
        <StatusDot tone="success" label={t("dev:gallery.online")} />
        <KbdSequence keys="Mod+Shift+P" />
        <Spinner label={t("dev:gallery.loading")} />
        <Skeleton className="h-4 w-24" />
        <div className="w-32">
          <ProgressBar value={60} label={t("dev:gallery.progress")} />
        </div>
        <RelativeTime date={THREE_MINUTES_AGO} className="text-muted text-sm" />
        <span className="text-git-added text-sm">{t("dev:gallery.added")}</span>
        <span className="text-git-modified text-sm">{t("dev:gallery.modified")}</span>
        <span className="text-git-deleted text-sm">{t("dev:gallery.deletedFile")}</span>
      </Block>
      <Block title={t("dev:gallery.tabs")}>
        <div className="flex w-full flex-col gap-2">
          <Tabs
            label={t("dev:gallery.tabs")}
            value={tab}
            onValueChange={setTab}
            items={[
              { value: "one", label: t("dev:gallery.tabOne") },
              { value: "two", label: t("dev:gallery.tabTwo") },
            ]}
          />
          <TabBar
            label={t("dev:gallery.openFiles")}
            items={openTabs.map((id) => ({ id, label: id, icon: File }))}
            activeId={activeTab}
            onSelect={setActiveTab}
            onClose={(id) => {
              setOpenTabs((tabs) => tabs.filter((tabId) => tabId !== id));
            }}
            onReorder={setOpenTabs}
          />
        </div>
      </Block>
      <Block title={t("dev:gallery.states")}>
        <div className="grid w-full grid-cols-2 gap-2">
          <EmptyState
            icon={Inbox}
            title={t("dev:gallery.emptyTitle")}
            description={t("dev:gallery.emptyDescription")}
            className="border-border rounded-md border"
          />
          <ErrorState
            error={new AppError("UNKNOWN")}
            onRetry={() => undefined}
            className="border-border rounded-md border"
          />
        </div>
      </Block>
      <Block title={t("dev:gallery.code")}>
        <CodeBlock code={SAMPLE_CODE} language="go" lineNumbers className="w-full" />
      </Block>
      <Block title={t("dev:gallery.lists")}>
        <div className="grid w-full grid-cols-[2fr_1fr] gap-2">
          <DataList
            label={t("dev:gallery.lists")}
            rows={ROWS}
            columns={columns}
            getRowId={(r) => r.id}
            selection={selection}
            onSelectionChange={setSelection}
            groupBy={(r) => r.language}
            className="border-border h-64 rounded-md border"
          />
          <TreeView
            label={t("dev:gallery.tree")}
            roots={TREE}
            loadChildren={(node) =>
              new Promise((resolve) => {
                setTimeout(() => {
                  resolve(
                    Array.from({ length: 5 }, (_, i) => ({
                      id: `${node.id}/${String(i)}`,
                      label: `file-${String(i)}.ts`,
                      icon: File,
                    })),
                  );
                }, 500);
              })
            }
            className="border-border h-64 rounded-md border"
          />
        </div>
      </Block>
    </div>
  );
}

/** Every shared component, in both themes. */
export function UiGallery() {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col">
      <ViewHeader
        icon={Palette}
        title={t("dev:gallery.title")}
        description={t("dev:gallery.description")}
      />
      <div className="grid grid-cols-1 2xl:grid-cols-2">
        {THEMES.map((theme) => (
          <div key={theme} data-theme={theme} className="bg-bg text-fg p-4">
            <h2 className="mb-3 text-sm font-semibold">
              {t(theme === "dark" ? "dev:gallery.dark" : "dev:gallery.light")}
            </h2>
            <Showcase />
          </div>
        ))}
      </div>
    </div>
  );
}
