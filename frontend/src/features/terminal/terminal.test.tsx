import { createMemoryHistory } from "@tanstack/react-router";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { usePanelState } from "@/app/layout/panels";
import { createAppRouter } from "@/app/router";
import {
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

import { readPreferences, terminalController, useTerminal } from "./controller";
import { ackFrame, binaryFrame, FRAME, inputFrame, openFrame, parseFrame } from "./protocol";
import { TerminalPanel } from "./TerminalPanel";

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

async function renderPanel() {
  const result = renderWithProviders(<TerminalPanel visible />);
  await waitFor(() => {
    expect(useTerminal.getState().status).toBe("running");
  });
  await waitFor(() => {
    expect(sent()[0]).toMatch(/^o:session-/);
  });
  return result;
}

describe("terminal protocol", () => {
  it("encodes the frames sent to Go", () => {
    expect(Array.from(openFrame("abc"))).toEqual([FRAME.open, 97, 98, 99]);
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
    const start = vi.spyOn(TerminalService, "Start");
    await renderPanel();
    expect(start).toHaveBeenCalledWith("pwsh", "", expect.any(Number), expect.any(Number));
    expect(useStatus.getState().terminals).toBe(1);
    // The welcome text of the mock is written, then acknowledged.
    await waitFor(
      () => {
        expect(sent().some((f) => f.startsWith("a:"))).toBe(true);
      },
      { timeout: 2000 },
    );
    expect(screen.getByRole("combobox", { name: "Shell" })).toHaveTextContent("PowerShell 7.4.6");
  });

  it("sends pasted text and confirms several lines first", async () => {
    await renderPanel();
    terminalController.paste("dir");
    await waitFor(() => {
      expect(sent()).toContain("i:dir");
    });
    terminalController.paste("echo a\necho b");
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
    const region = screen.getByRole("region", { name: "Terminal" });
    const target = region.firstElementChild ?? region;
    fireEvent.contextMenu(target);
    await waitFor(() => {
      expect(sent()).toContain("i:git status");
    });
  });

  it("shows the exit code and restarts with another shell", async () => {
    const close = vi.spyOn(TerminalService, "Close");
    const start = vi.spyOn(TerminalService, "Start");
    const { user } = await renderPanel();
    const first = useTerminal.getState().session?.id;
    socket().push(mockExitFrame(3));
    expect(await screen.findByText("The shell exited with code 3")).toBeInTheDocument();
    expect(useStatus.getState().terminals).toBe(0);

    await user.click(screen.getByRole("combobox", { name: "Shell" }));
    await user.click(await screen.findByRole("option", { name: "Command Prompt" }));
    await user.click(screen.getByRole("button", { name: "Restart" }));
    await waitFor(() => {
      expect(start).toHaveBeenLastCalledWith("cmd", "", expect.any(Number), expect.any(Number));
    });
    expect(close).toHaveBeenCalledWith(first);
    await waitFor(() => {
      expect(useTerminal.getState().status).toBe("running");
    });
  });

  it("measures the key latency only when asked", async () => {
    await renderPanel();
    expect("__nexoraTerminalMetrics" in window).toBe(false);
    terminalController.reset();
    sessionStorage.setItem("nexora.terminalMetrics", "1");
    try {
      await renderPanel();
      const metrics = (window as unknown as { __nexoraTerminalMetrics: { latencies: number[] } })
        .__nexoraTerminalMetrics;
      // The mock shell echoes what it receives.
      (terminalController as unknown as { term: { input: (data: string) => void } }).term.input(
        "k",
      );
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

  it("attaches to the terminal left open after a reload", async () => {
    mockTerminal.sessions.push(
      makeTerminalSession({ id: "session-old", shellId: "cmd", shellKind: "cmd" }),
    );
    const start = vi.spyOn(TerminalService, "Start");
    await renderPanel();
    expect(sent()[0]).toBe("o:session-old");
    expect(start).not.toHaveBeenCalled();
  });

  it("explains that no shell was found", async () => {
    mockTerminal.shells = [];
    renderWithProviders(<TerminalPanel visible />);
    expect(await screen.findByText("No shell was found on this computer.")).toBeInTheDocument();
  });
});

describe("terminal in a project", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("opens the bottom panel and starts the shell in the folder of the project", async () => {
    mockProjects.push(mockProject({ id: "p1", title: "nexora", path: "C:\\code\\nexora" }));
    const start = vi.spyOn(TerminalService, "Start");
    const router = createAppRouter(createMemoryHistory({ initialEntries: ["/dashboard"] }));
    render(<App router={router} />);
    await screen.findAllByRole("heading", { level: 1 });
    await act(() => terminalController.openInProject({ id: "p1", title: "nexora" }));
    expect(start).toHaveBeenCalledWith("pwsh", "p1", expect.any(Number), expect.any(Number));
    expect(useTerminal.getState().session?.dir).toBe("C:\\code\\nexora");
    expect(usePanelState.getState().bottom).toBe(false);
    expect(
      await screen.findByText("nexora", { selector: "[data-selectable]" }),
    ).toBeInTheDocument();

    // Restarting keeps the project.
    await act(() => terminalController.start("cmd"));
    expect(start).toHaveBeenLastCalledWith("cmd", "p1", expect.any(Number), expect.any(Number));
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
  });
});
