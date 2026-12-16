/**
 * Test data. Each factory returns a valid object with neutral values;
 * pass only the fields the test is about.
 */
import { QueryClient } from "@tanstack/react-query";

import type { Job, TerminalSession, TerminalShell } from "@/mocks/bindings";
import { mockProject } from "@/mocks/bindings";

/** A project of the catalogue (a clean GitHub repository by default). */
export const makeProject = mockProject;

/** A background job, running by default. */
export function makeJob(overrides: Partial<Job> = {}): Job {
  return {
    id: "job-1",
    kind: "test.job",
    state: "running",
    done: 0,
    total: 0,
    createdAt: 0,
    ...overrides,
  };
}

/** A detected shell: PowerShell 7 by default. */
export function makeShell(overrides: Partial<TerminalShell> = {}): TerminalShell {
  return {
    id: "pwsh",
    kind: "pwsh",
    path: "C:\\Program Files\\PowerShell\\7\\pwsh.exe",
    version: "7.4.6",
    distro: "",
    default: false,
    errorCode: "",
    ...overrides,
  };
}

/** An open terminal. */
export function makeTerminalSession(overrides: Partial<TerminalSession> = {}): TerminalSession {
  return {
    id: "session-1",
    shellId: "pwsh",
    shellKind: "pwsh",
    dir: "C:\\Users\\me",
    createdAt: 1,
    exited: false,
    exitCode: 0,
    title: "",
    projectId: "",
    profileId: "",
    commandId: "",
    runsCommand: false,
    ...overrides,
  };
}

/**
 * A QueryClient for tests: no retry (a failure shows at once) and no
 * garbage collection during the test.
 */
export function createTestQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: { retry: false, gcTime: Infinity, refetchOnWindowFocus: false },
      mutations: { retry: false },
    },
  });
}
