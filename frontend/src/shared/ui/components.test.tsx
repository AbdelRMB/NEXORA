import { act, screen, waitFor, within } from "@testing-library/react";
import { Folder } from "lucide-react";
import { useState } from "react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { initI18n } from "@/shared/i18n";
import {
  Button,
  type Column,
  ConfirmDialog,
  DataList,
  Dialog,
  DropdownMenu,
  IconButton,
  MAX_TOASTS,
  SearchInput,
  SegmentedControl,
  Switch,
  TabBar,
  Tabs,
  TabsContent,
  toast,
  Toaster,
  TreeView,
  useToasts,
} from "@/shared/ui";
import { expectNoA11yViolations, renderWithProviders } from "@/test/render";

beforeAll(async () => {
  await initI18n("en");
});

describe("Button", () => {
  it("runs on click, Enter and Space", async () => {
    const onClick = vi.fn();
    const { user } = renderWithProviders(<Button onClick={onClick}>Save</Button>);
    const button = screen.getByRole("button", { name: "Save" });
    await user.click(button);
    button.focus();
    await user.keyboard("{Enter}");
    await user.keyboard(" ");
    expect(onClick).toHaveBeenCalledTimes(3);
  });

  it("is disabled and busy while loading", () => {
    renderWithProviders(<Button loading>Save</Button>);
    const button = screen.getByRole("button", { name: "Save" });
    expect(button).toBeDisabled();
    expect(button).toHaveAttribute("aria-busy", "true");
  });

  it("gives icon buttons an accessible name", async () => {
    const { container } = renderWithProviders(<IconButton icon={Folder} label="Open folder" />);
    expect(screen.getByRole("button", { name: "Open folder" })).toBeInTheDocument();
    await expectNoA11yViolations(container);
  });
});

describe("SearchInput", () => {
  it("clears with Escape", async () => {
    function Harness() {
      const [value, setValue] = useState("");
      return <SearchInput value={value} onValueChange={setValue} aria-label="Search" />;
    }
    const { user } = renderWithProviders(<Harness />);
    const input = screen.getByRole("searchbox", { name: "Search" });
    await user.type(input, "nexora");
    expect(input).toHaveValue("nexora");
    await user.keyboard("{Escape}");
    expect(input).toHaveValue("");
  });
});

describe("Dialog", () => {
  it("traps the focus and closes with Escape", async () => {
    function Harness() {
      const [open, setOpen] = useState(true);
      return (
        <Dialog open={open} onOpenChange={setOpen} title="Rename">
          <input aria-label="Name" />
        </Dialog>
      );
    }
    const { user } = renderWithProviders(<Harness />);
    const dialog = screen.getByRole("dialog", { name: "Rename" });
    await user.tab();
    await user.tab();
    await user.tab();
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });
});

describe("ConfirmDialog", () => {
  it("requires the confirmation text before running the operation", async () => {
    const onConfirm = vi.fn();
    const { user } = renderWithProviders(
      <ConfirmDialog
        open
        onOpenChange={() => undefined}
        title="Delete branch?"
        consequences={["Unmerged commits are lost."]}
        confirmationText="feature/x"
        confirmLabel="Delete"
        onConfirm={onConfirm}
      />,
    );
    const dialog = screen.getByRole("alertdialog", { name: "Delete branch?" });
    expect(within(dialog).getByText("Unmerged commits are lost.")).toBeInTheDocument();
    // Cancel has the initial focus: Enter must never confirm by accident.
    expect(document.activeElement).toHaveTextContent("Cancel");
    const confirm = within(dialog).getByRole("button", { name: "Delete" });
    expect(confirm).toBeDisabled();
    await user.type(within(dialog).getByRole("textbox"), "feature/x");
    await user.click(confirm);
    expect(onConfirm).toHaveBeenCalledOnce();
  });
});

describe("DropdownMenu", () => {
  it("opens from the keyboard and runs an item", async () => {
    const onSelect = vi.fn();
    const { user } = renderWithProviders(
      <DropdownMenu
        trigger={<Button>Actions</Button>}
        items={[
          { kind: "item", id: "a", label: "Rename", shortcut: "F2", onSelect },
          { kind: "item", id: "b", label: "Delete", danger: true, onSelect: vi.fn() },
        ]}
      />,
    );
    screen.getByRole("button", { name: "Actions" }).focus();
    await user.keyboard("{Enter}");
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem")).toHaveLength(2);
    await user.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledOnce();
  });
});

describe("Tabs and SegmentedControl", () => {
  it("move with the arrow keys", async () => {
    function Harness() {
      const [tab, setTab] = useState("a");
      const [mode, setMode] = useState<"x" | "y">("x");
      return (
        <>
          <Tabs
            label="Sections"
            value={tab}
            onValueChange={setTab}
            items={[
              { value: "a", label: "Changes" },
              { value: "b", label: "History" },
            ]}
          >
            <TabsContent value="a">Changes</TabsContent>
            <TabsContent value="b">History</TabsContent>
          </Tabs>
          <SegmentedControl
            label="Mode"
            value={mode}
            onValueChange={setMode}
            options={[
              { value: "x", label: "List" },
              { value: "y", label: "Grid" },
            ]}
          />
        </>
      );
    }
    const { user, container } = renderWithProviders(<Harness />);
    screen.getByRole("tab", { name: "Changes" }).focus();
    await user.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "History" })).toHaveAttribute("aria-selected", "true");
    await expectNoA11yViolations(container);
  });

  it("toggles a switch with Space", async () => {
    const onChange = vi.fn();
    const { user } = renderWithProviders(
      <Switch label="Wrap lines" checked={false} onCheckedChange={onChange} />,
    );
    screen.getByRole("switch", { name: "Wrap lines" }).focus();
    await user.keyboard(" ");
    expect(onChange).toHaveBeenCalledWith(true);
  });
});

describe("TabBar", () => {
  it("selects with the arrows and closes with Delete", async () => {
    const onSelect = vi.fn();
    const onClose = vi.fn();
    const { user } = renderWithProviders(
      <TabBar
        label="Open files"
        items={[
          { id: "a", label: "a.go" },
          { id: "b", label: "b.go" },
        ]}
        activeId="a"
        onSelect={onSelect}
        onClose={onClose}
      />,
    );
    screen.getByRole("tab", { name: /a\.go/ }).focus();
    await user.keyboard("{ArrowRight}");
    expect(onSelect).toHaveBeenCalledWith("b");
    await user.keyboard("{Delete}");
    expect(onClose).toHaveBeenCalledWith("b");
    expect(screen.getByRole("button", { name: "Close a.go" })).toBeInTheDocument();
  });
});

// jsdom has no layout: give the virtualised lists a viewport.
beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(480);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(640);
});

interface Row {
  id: string;
  name: string;
  size: number;
}

describe("DataList", () => {
  const rows: Row[] = [
    { id: "1", name: "beta", size: 2 },
    { id: "2", name: "alpha", size: 10 },
    { id: "3", name: "gamma", size: 1 },
  ];
  const columns: Column<Row>[] = [
    { id: "name", header: "Name", width: 120, sortValue: (r) => r.name, cell: (r) => r.name },
    { id: "size", header: "Size", width: 80, sortValue: (r) => r.size, cell: (r) => r.size },
  ];

  function Harness({ onActivate }: { onActivate: (row: Row) => void }) {
    const [selection, setSelection] = useState<Set<string>>(new Set());
    return (
      <DataList
        label="Projects"
        rows={rows}
        columns={columns}
        getRowId={(r) => r.id}
        selection={selection}
        onSelectionChange={setSelection}
        onActivate={onActivate}
        defaultSort={{ columnId: "name", direction: "asc" }}
      />
    );
  }

  it("sorts, selects with the keyboard and activates with Enter", async () => {
    const onActivate = vi.fn();
    const { user, container } = renderWithProviders(<Harness onActivate={onActivate} />);
    const grid = screen.getByRole("grid", { name: "Projects" });
    const names = () =>
      within(grid)
        .getAllByRole("row")
        .slice(1)
        .map((row) => row.textContent);
    expect(names()).toEqual(["alpha10", "beta2", "gamma1"]);

    grid.focus();
    await user.keyboard("{ArrowDown}{Shift>}{ArrowDown}{/Shift}");
    const selected = within(grid)
      .getAllByRole("row")
      .filter((row) => row.getAttribute("aria-selected") === "true");
    expect(selected.map((row) => row.textContent)).toEqual(["beta2", "gamma1"]);
    await user.keyboard("{Enter}");
    expect(onActivate).toHaveBeenCalledWith(rows[2]);

    await user.click(within(grid).getByRole("button", { name: "Size" }));
    expect(names()).toEqual(["gamma1", "beta2", "alpha10"]);
    await expectNoA11yViolations(container);
  });
});

describe("TreeView", () => {
  it("expands lazily and navigates with the arrows", async () => {
    const loadChildren = vi.fn(() => Promise.resolve([{ id: "src/main.go", label: "main.go" }]));
    const onSelect = vi.fn();
    const { user } = renderWithProviders(
      <TreeView
        label="Files"
        roots={[
          { id: "src", label: "src", hasChildren: true },
          { id: "go.mod", label: "go.mod" },
        ]}
        loadChildren={loadChildren}
        onSelect={onSelect}
      />,
    );
    const tree = screen.getByRole("tree", { name: "Files" });
    tree.focus();
    await user.keyboard("{ArrowRight}");
    expect(loadChildren).toHaveBeenCalledOnce();
    expect(await within(tree).findByRole("treeitem", { name: "main.go" })).toHaveAttribute(
      "aria-level",
      "2",
    );
    await user.keyboard("{ArrowRight}{Enter}");
    expect(onSelect).toHaveBeenCalledWith({ id: "src/main.go", label: "main.go" });
    await user.keyboard("{ArrowLeft}");
    await user.keyboard("{ArrowLeft}");
    expect(within(tree).getByRole("treeitem", { name: "src" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
  });
});

describe("toasts", () => {
  it("keeps errors, limits the stack and tracks progress", async () => {
    renderWithProviders(<Toaster />);
    act(() => {
      toast.error("Push failed");
    });
    expect(await screen.findByText("Push failed")).toBeInTheDocument();
    expect(useToasts.getState().toasts[0]?.persistent).toBe(true);

    act(() => {
      for (let i = 0; i < MAX_TOASTS + 2; i++) toast.info(`Info ${String(i)}`);
    });
    expect(useToasts.getState().toasts).toHaveLength(MAX_TOASTS);

    let handle: ReturnType<typeof toast.progress> | undefined;
    act(() => {
      handle = toast.progress("Cloning");
      handle.update(50);
    });
    expect(screen.getByRole("progressbar", { name: "Cloning" })).toHaveAttribute(
      "aria-valuenow",
      "50",
    );
    act(() => {
      handle?.done("Cloned");
    });
    expect(useToasts.getState().toasts.at(-1)).toMatchObject({
      tone: "success",
      title: "Cloned",
      persistent: false,
    });
    act(() => {
      for (const t of useToasts.getState().toasts) toast.dismiss(t.id);
    });
  });
});
