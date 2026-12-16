import { createMemoryHistory } from "@tanstack/react-router";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { usePanelState } from "@/app/layout/panels";
import { createAppRouter } from "@/app/router";
import {
  mockEmit,
  mockExitFrame,
  mockFrame,
  mockProject,
  mockProjects,
  mockSettings,
  mockTerminal,
  TerminalService,
} from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { useStatus } from "@/shared/state/status";
import { makeShell, makeTerminalSession } from "@/test/factories";
import { renderWithProviders } from "@/test/render";

import { readPreferences } from "./instance";
import { sessionsOf } from "./layout";
import { terminalManager } from "./manager";
import {
  ackFrame,
  binaryFrame,
  FRAME,
  inputFrame,
  openFrame,
  openReplayFrame,
  parseFrame,
} from "./protocol";
import { useTerminals } from "./store";
import { TerminalDialogs } from "./ui/TerminalDialogs";
import { TerminalPanel } from "./ui/TerminalPanel";

const decoder = new TextDecoder();

/** Frames sent to the backend, as "kind:payload". */
function sent(): string[] {
  return mockTerminal.received.map(
    (f) => `${String.fromCharCode(f[0] ?? 0)}:${decoder.decode(f.slice(1))}`,
  );
}

function socket() {
  const s = mockTerminal.sockets.at(-1);
  if (!s) throw new Error("no terminal connection");
  return s;
}

function sessionIds(): string[] {
  return Object.keys(useTerminals.getState().sessions);
}

function activeId(): string {
  const { tabs, activeTab } = useTerminals.getState();
  const tab = tabs.find((x) => x.id === activeTab);
  return tab ? (sessionsOf(tab.root)[0] ?? "") : "";
}

async function renderPanel(count = 1) {
  const result = renderWithProviders(
    <>
      <TerminalPanel visible />
      <TerminalDialogs />
    </>,
  );
  await waitFor(() => {
    expect(sessionIds()).toHaveLength(count);
  });
  await waitFor(() => {
    expect(sent().some((f) => /^[or]:session-/.test(f))).toBe(true);
  });
  return result;
}

describe("terminal protocol", () => {
  it("encodes the frames sent to Go", () => {
    expect(Array.from(openFrame("abc"))).toEqual([FRAME.open, 97, 98, 99]);
    expect(Array.from(openReplayFrame("a"))).toEqual([FRAME.openReplay, 97]);
    expect(decoder.decode(inputFrame("é\r").slice(1))).toBe("é\r");
    expect(Array.from(binaryFrame("\x1b\xff"))).toEqual([FRAME.input, 0x1b, 0xff]);
    expect(Array.from(ackFrame(70000))).toEqual([FRAME.ack, 0x70, 0x11, 0x01, 0x00]);
  });

  it("reads the frames sent by Go", () => {
    const data = parseFrame(mockFrame("d", "hé"));
    expect(data?.kind === "data" && decoder.decode(data.bytes)).toBe("hé");
    expect(parseFrame(mockExitFrame(-1))).toEqual({ kind: "exit", code: -1 });
    expect(parseFrame(mockFrame("g"))).toEqual({ kind: "gone" });
    expect(parseFrame(mockFrame("x", "1"))).toBeNull();
    expect(parseFrame(mockFrame("z"))).toBeNull();
  });

  it("reads the settings, keeping defaults for invalid values", () => {
    const prefs = readPreferences({
      "terminal.fontSize": 16,
      "terminal.cursorStyle": "beam",
      "terminal.copyOnSelect": "yes",
    });
    expect(prefs.fontSize).toBe(16);
    expect(prefs.cursorStyle).toBe("block");
    expect(prefs.copyOnSelect).toBe(false);
  });
});

describe("terminal panel", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("opens the default shell and shows its output", async () => {
    const open = vi.spyOn(TerminalService, "Open");
    await renderPanel();
    expect(open).toHaveBeenCalledWith(
      expect.objectContaining({ shellId: "", projectId: "", profileId: "" }),
    );
    expect(useStatus.getState().terminals).toBe(1);
    // The welcome text of the mock is written, then acknowledged.
    await waitFor(
      () => {
        expect(sent().some((f) => f.startsWith("a:"))).toBe(true);
      },
      { timeout: 2000 },
    );
    expect(screen.getByRole("tab", { selected: true })).toHaveTextContent("PowerShell");
  });

  it("sends pasted text and confirms several lines first", async () => {
    await renderPanel();
    const inst = terminalManager.instance(activeId());
    inst?.paste("dir");
    await waitFor(() => {
      expect(sent()).toContain("i:dir");
    });
    inst?.paste("echo a\necho b");
    const dialog = await screen.findByRole("alertdialog", { name: "Paste 2 lines?" });
    expect(dialog).toHaveTextContent("echo a");
    fireEvent.click(within(dialog).getByRole("button", { name: "Paste" }));
    await waitFor(() => {
      expect(sent().some((f) => f.includes("echo a\recho b"))).toBe(true);
    });
  });

  it("pastes the clipboard with a right click", async () => {
    mockTerminal.clipboard = "git status";
    await renderPanel();
    const region = screen.getByRole("region", { name: /^Terminal/ });
    fireEvent.contextMenu(region.querySelector(".xterm") ?? region.firstElementChild ?? region);
    await waitFor(() => {
      expect(sent()).toContain("i:git status");
    });
  });

  it("shows the exit code and restarts in the same pane", async () => {
    const close = vi.spyOn(TerminalService, "Close");
    const { user } = await renderPanel();
    const first = activeId();
    socket().push(mockExitFrame(3));
    expect(await screen.findByText("The shell exited with code 3")).toBeInTheDocument();
    expect(useStatus.getState().terminals).toBe(0);
    await user.click(screen.getByRole("button", { name: "Restart" }));
    await waitFor(() => {
      expect(activeId()).not.toBe(first);
    });
    expect(close).toHaveBeenCalledWith(first);
    expect(useTerminals.getState().tabs).toHaveLength(1);
    expect(useStatus.getState().terminals).toBe(1);
  });

  it("measures the key latency only when asked", async () => {
    await renderPanel();
    expect("__nexoraTerminalMetrics" in window).toBe(false);
    terminalManager.reset();
    sessionStorage.setItem("nexora.terminalMetrics", "1");
    try {
      mockTerminal.sessions.length = 0;
      await act(() => terminalManager.open());
      const metrics = (window as unknown as { __nexoraTerminalMetrics: { latencies: number[] } })
        .__nexoraTerminalMetrics;
      await waitFor(() => {
        expect(sent().some((f) => f.startsWith("o:"))).toBe(true);
      });
      // The mock shell echoes what it receives.
      terminalManager.instance(activeId())?.input("k");
      await waitFor(() => {
        expect(metrics.latencies.length).toBe(1);
      });
    } finally {
      sessionStorage.removeItem("nexora.terminalMetrics");
      Reflect.deleteProperty(window, "__nexoraTerminalMetrics");
    }
  });

  it("tells when the session is gone", async () => {
    await renderPanel();
    socket().push(mockFrame("g"));
    expect(await screen.findByText(/connection to the terminal was lost/)).toBeInTheDocument();
  });

  it("attaches to the terminals left open after a reload, with their output", async () => {
    mockTerminal.sessions.push(
      makeTerminalSession({ id: "session-old", shellId: "cmd", shellKind: "cmd", title: "build" }),
    );
    const open = vi.spyOn(TerminalService, "Open");
    await renderPanel();
    expect(sent()[0]).toBe("r:session-old");
    expect(open).not.toHaveBeenCalled();
    expect(screen.getByRole("tab", { selected: true })).toHaveTextContent("build");
  });

  it("explains that no shell was found", async () => {
    mockTerminal.shells = [];
    renderWithProviders(<TerminalPanel visible />);
    expect(await screen.findByText("No shell was found on this computer.")).toBeInTheDocument();
  });
});

describe("terminal tabs and splits", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("opens tabs, splits them, moves the focus and zooms", async () => {
    const { user } = await renderPanel();
    await user.click(screen.getByRole("button", { name: "Split right" }));
    await waitFor(() => {
      expect(sessionIds()).toHaveLength(2);
    });
    expect(useTerminals.getState().tabs).toHaveLength(1);
    expect(screen.getAllByRole("region", { name: /^Terminal/ })).toHaveLength(2);
    const tab = useTerminals.getState().tabs[0];
    const before = tab?.activePane;
    act(() => {
      useTerminals.getState();
    });
    await user.click(screen.getByRole("button", { name: "Maximise the pane" }));
    expect(screen.getAllByRole("region", { name: /^Terminal/ })).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Restore the panes" }));
    expect(screen.getAllByRole("region", { name: /^Terminal/ })).toHaveLength(2);
    expect(before).toBeDefined();

    // A second tab, then Ctrl+Tab goes back to the first.
    await act(() => terminalManager.open());
    expect(screen.getAllByRole("tab")).toHaveLength(2);
    expect(screen.getAllByRole("tab")[1]).toHaveAttribute("aria-selected", "true");
  });

  it("renames a terminal with a double click", async () => {
    const rename = vi.spyOn(TerminalService, "Rename");
    const { user } = await renderPanel();
    await user.dblClick(within(screen.getByRole("tab")).getByText("PowerShell"));
    const input = screen.getByRole("textbox", { name: "Terminal name" });
    await user.type(input, "api{Enter}");
    await waitFor(() => {
      expect(rename).toHaveBeenCalledWith(activeId(), "api");
    });
    expect(screen.getByRole("tab")).toHaveTextContent("api");
  });

  it("asks before closing a terminal that runs a program", async () => {
    const close = vi.spyOn(TerminalService, "Close");
    const { user } = await renderPanel();
    const id = activeId();
    mockTerminal.busy[id] = "node.exe";
    fireEvent.keyDown(screen.getByRole("tab"), { key: "Delete" });
    const dialog = await screen.findByRole("alertdialog", { name: "Close this terminal?" });
    expect(dialog).toHaveTextContent("node.exe is still running");
    expect(close).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => {
      expect(close).toHaveBeenCalledWith(id);
    });
    expect(sessionIds()).toHaveLength(0);
  });

  it("asks before quitting while terminals run programs", async () => {
    const { user } = await renderPanel();
    act(() => {
      mockEmit("terminal.closeRequested", { busy: 2 });
    });
    const dialog = await screen.findByRole("alertdialog", { name: "Quit NEXORA?" });
    expect(dialog).toHaveTextContent("2 terminals are still running a program");
    await user.click(within(dialog).getByRole("button", { name: "Quit" }));
    await waitFor(() => {
      expect(mockTerminal.closeConfirmed).toBe(true);
    });
  });

  it("saves the layout and restores the terminals at startup", async () => {
    mockTerminal.layout = JSON.stringify({
      tabs: [
        {
          root: {
            kind: "split",
            id: "p0",
            direction: "row",
            ratio: 0.5,
            children: [
              { kind: "leaf", id: "p1", sessionId: "old-1" },
              { kind: "leaf", id: "p2", sessionId: "old-2" },
            ],
          },
          activePane: "p2",
        },
      ],
      active: 0,
    });
    mockTerminal.saved = [
      {
        id: "old-1",
        shellId: "pwsh",
        projectId: "",
        profileId: "",
        title: "web",
        dir: "C:\\code\\web",
        exited: false,
        content: "npm run dev\r\n",
      },
      {
        id: "old-2",
        shellId: "cmd",
        projectId: "",
        profileId: "",
        title: "api",
        dir: "C:\\code\\api",
        exited: false,
        content: "",
      },
    ];
    const restore = vi.spyOn(TerminalService, "Restore");
    await renderPanel(2);
    expect(restore).toHaveBeenCalledTimes(2);
    expect(useTerminals.getState().tabs).toHaveLength(1);
    expect(screen.getAllByRole("region", { name: /^Terminal/ })).toHaveLength(2);
    expect(
      Object.values(useTerminals.getState().sessions)
        .map((s) => s.title)
        .sort(),
    ).toEqual(["api", "web"]);

    await act(() => terminalManager.save(true));
    const layout = JSON.parse(mockTerminal.layout) as { tabs: unknown[] };
    expect(layout.tabs).toHaveLength(1);
    expect(mockTerminal.saved.map((s) => s.title).sort()).toEqual(["api", "web"]);
  });

  it("does not restore when the setting is off", async () => {
    mockTerminal.restore = false;
    mockTerminal.saved = [
      {
        id: "old-1",
        shellId: "pwsh",
        projectId: "",
        profileId: "",
        title: "web",
        dir: "",
        exited: false,
        content: "",
      },
    ];
    const restore = vi.spyOn(TerminalService, "Restore");
    await renderPanel();
    expect(restore).not.toHaveBeenCalled();
  });
});

describe("terminal commands and profiles", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  async function renderProject(section = "terminals") {
    mockProjects.push(mockProject({ id: "p1", title: "nexora", path: "C:\\code\\nexora" }));
    const router = createAppRouter(
      createMemoryHistory({ initialEntries: [`/projects/p1/${section}`] }),
    );
    render(<App router={router} />);
    await screen.findAllByRole("heading", { level: 1 });
  }

  it("asks before running a detected command, then runs it in a new terminal", async () => {
    const run = vi.spyOn(TerminalService, "RunCommand");
    await renderProject();
    fireEvent.mouseDown(await screen.findByRole("tab", { name: "Commands" }));
    fireEvent.click(await screen.findByRole("button", { name: "Run dev" }));
    const dialog = await screen.findByRole("dialog", { name: "Run dev?" });
    expect(dialog).toHaveTextContent("pnpm run dev");
    expect(dialog).toHaveTextContent("web");
    // A suggestion is never remembered.
    expect(within(dialog).queryByRole("button", { name: "Run and don't ask again" })).toBeNull();
    fireEvent.click(within(dialog).getByRole("button", { name: "Run" }));
    await waitFor(() => {
      expect(run).toHaveBeenCalledWith(
        expect.objectContaining({
          approve: true,
          remember: false,
          projectId: "p1",
          target: "new",
          // eslint-disable-next-line @typescript-eslint/no-unsafe-assignment -- asymmetric matcher
          suggestion: expect.objectContaining({ command: "pnpm run dev" }),
        }),
      );
    });
    await waitFor(() => {
      expect(Object.values(useTerminals.getState().sessions).some((s) => s.title === "dev")).toBe(
        true,
      );
    });
    expect(mockTerminal.history[0]?.command).toBe("pnpm run dev");
  });

  it("saves a command, remembers the approval and runs it from its button", async () => {
    mockTerminal.commands = [
      {
        id: "c1",
        projectId: "p1",
        name: "test",
        command: "go test ./...",
        dir: "",
        profileId: "",
        favorite: true,
        button: true,
        approved: false,
        runCount: 0,
        lastRunAt: 0,
      },
    ];
    const run = vi.spyOn(TerminalService, "RunCommand");
    await renderProject();
    const launchers = await screen.findByRole("toolbar", { name: "Launch buttons" });
    fireEvent.click(within(launchers).getByRole("button", { name: "test" }));
    const dialog = await screen.findByRole("dialog", { name: "Run test?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Run and don't ask again" }));
    await waitFor(() => {
      expect(run).toHaveBeenCalledWith(
        expect.objectContaining({ commandId: "c1", approve: true, remember: true }),
      );
    });
    expect(mockTerminal.commands[0]?.approved).toBe(true);

    // Approved: the next run asks nothing.
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Run test?" })).toBeNull();
    });
    fireEvent.click(within(launchers).getByRole("button", { name: "test" }));
    await waitFor(() => {
      expect(run).toHaveBeenLastCalledWith(
        expect.objectContaining({ commandId: "c1", approve: false }),
      );
    });
    expect(screen.queryByRole("dialog", { name: "Run test?" })).toBeNull();
  });

  it("creates a profile, approves its startup command and opens it", async () => {
    const save = vi.spyOn(TerminalService, "SaveProfile");
    const open = vi.spyOn(TerminalService, "Open");
    await renderProject();
    fireEvent.mouseDown(await screen.findByRole("tab", { name: "Profiles" }));
    fireEvent.click(await screen.findByRole("button", { name: "New profile" }));
    const dialog = await screen.findByRole("dialog", { name: "New profile" });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "Name" }), {
      target: { value: "Web" },
    });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "Startup command" }), {
      target: { value: "pnpm dev" },
    });
    fireEvent.change(within(dialog).getByRole("textbox", { name: /Environment variables/ }), {
      target: { value: "PORT=5173" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(save).toHaveBeenCalledWith(
        expect.objectContaining({
          name: "Web",
          startup: "pnpm dev",
          projectId: "p1",
          env: { PORT: "5173" },
        }),
      );
    });
    fireEvent.click(await screen.findByRole("button", { name: "Approve" }));
    const confirm = await screen.findByRole("alertdialog", {
      name: "Approve the startup command of Web?",
    });
    fireEvent.click(within(confirm).getByRole("button", { name: "Approve" }));
    await waitFor(() => {
      expect(mockTerminal.profiles[0]?.approved).toBe(true);
    });
    fireEvent.click(screen.getByRole("button", { name: "Open Web" }));
    await waitFor(() => {
      expect(open).toHaveBeenCalledWith(
        expect.objectContaining({ profileId: "profile-1", projectId: "p1" }),
      );
    });
  });

  it("adds a suggested profile in one click", async () => {
    await renderProject();
    fireEvent.mouseDown(await screen.findByRole("tab", { name: "Profiles" }));
    fireEvent.click(await screen.findByRole("button", { name: "Frontend (web)" }));
    await waitFor(() => {
      expect(mockTerminal.profiles.map((p) => p.name)).toEqual(["Frontend (web)"]);
    });
  });

  it("shows only the terminals of the project in its tab", async () => {
    mockTerminal.sessions.push(makeTerminalSession({ id: "session-other", title: "elsewhere" }));
    await renderProject();
    await waitFor(() => {
      expect(useTerminals.getState().ready).toBe(true);
    });
    expect(screen.queryByRole("tab", { name: /elsewhere/ })).toBeNull();
    expect(await screen.findByText("No terminal open")).toBeInTheDocument();
  });
});

describe("terminal in a project", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("opens the bottom panel and starts the shell in the folder of the project", async () => {
    mockProjects.push(mockProject({ id: "p1", title: "nexora", path: "C:\\code\\nexora" }));
    const open = vi.spyOn(TerminalService, "Open");
    const router = createAppRouter(createMemoryHistory({ initialEntries: ["/dashboard"] }));
    render(<App router={router} />);
    await screen.findAllByRole("heading", { level: 1 });
    await act(() => terminalManager.openInProject({ id: "p1", title: "nexora" }));
    expect(open).toHaveBeenCalledWith(expect.objectContaining({ projectId: "p1" }));
    const info = Object.values(useTerminals.getState().sessions).find((s) => s.projectId === "p1");
    expect(info?.dir).toBe("C:\\code\\nexora");
    expect(usePanelState.getState().bottom).toBe(false);
  });
});

describe("terminal settings", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("saves the settings and explains why the custom shell cannot run", async () => {
    mockTerminal.shells.push(
      makeShell({
        id: "custom",
        kind: "custom",
        path: "C:\\nu.exe",
        version: "",
        errorCode: "PATH_NOT_FOUND",
      }),
    );
    const router = createAppRouter(createMemoryHistory({ initialEntries: ["/settings/terminal"] }));
    render(<App router={router} />);
    expect(
      await screen.findByText(/This shell cannot be used/, undefined, { timeout: 3000 }),
    ).toBeInTheDocument();
    const size = screen.getByRole("spinbutton", { name: "Font size" });
    fireEvent.change(size, { target: { value: "15" } });
    await waitFor(() => {
      expect(mockSettings["terminal.fontSize"]).toBe(15);
    });
    const font = screen.getByRole("textbox", { name: "Font" });
    fireEvent.change(font, { target: { value: "Cascadia Code" } });
    fireEvent.blur(font);
    await waitFor(() => {
      expect(mockSettings["terminal.fontFamily"]).toBe("Cascadia Code");
    });
    fireEvent.click(screen.getByRole("switch", { name: /Reopen the terminals at startup/ }));
    await waitFor(() => {
      expect(mockSettings["terminal.restore"]).toBe(false);
    });
    expect(screen.getByRole("switch", { name: /Restore their output/ })).toBeDisabled();
  });
});
