import { create } from "zustand";

import type { TerminalCommand, TerminalSuggestion } from "@/shared/lib/ipc";

import { terminalManager } from "./manager";
import { activeSessionId } from "./store";

export type RunTarget = "new" | "active";

/** A run waiting for the approval of the user. */
export type ConsentRequest =
  | { kind: "saved"; command: TerminalCommand; projectId: string; target: RunTarget }
  | { kind: "suggestion"; suggestion: TerminalSuggestion; projectId: string; target: RunTarget };

export const useConsent = create<{ request: ConsentRequest | null }>(() => ({ request: null }));

/**
 * Runs a saved command or a suggestion. A saved command approved earlier
 * (same text) runs at once; anything else shows the consent dialog first.
 */
export function requestRun(request: ConsentRequest): Promise<void> {
  if (request.target === "active" && activeSessionId() === null)
    request = { ...request, target: "new" };
  if (request.kind === "saved" && request.command.approved) {
    return terminalManager.run({
      commandId: request.command.id,
      suggestion: null,
      projectId: request.projectId,
      approve: false,
      remember: false,
      target: request.target,
    });
  }
  useConsent.setState({ request });
  return Promise.resolve();
}

/** The user approved the pending run (and maybe asked not to be asked again). */
export async function approveRun(remember: boolean, target: RunTarget): Promise<void> {
  const r = useConsent.getState().request;
  useConsent.setState({ request: null });
  if (!r) return;
  await terminalManager.run({
    commandId: r.kind === "saved" ? r.command.id : "",
    suggestion: r.kind === "suggestion" ? r.suggestion : null,
    projectId: r.projectId,
    approve: true,
    remember: remember && r.kind === "saved",
    target: target === "active" && activeSessionId() === null ? "new" : target,
  });
}
