import { useEffect, useSyncExternalStore } from "react";

import type { LucideIcon } from "@/shared/ui/Icon";

export interface Command {
  id: string;
  /** Translation key of the title shown in the palette. */
  titleKey: string;
  /** Values of the title (a saved command name). */
  titleParams?: Record<string, string>;
  /** Translation key of the palette group. */
  groupKey: string;
  icon?: LucideIcon;
  /** Id of the shortcut that runs the same action, to display its keys. */
  shortcutId?: string;
  /** Extra search words (not displayed). */
  keywords?: readonly string[];
  run: () => void;
}

/** Commands of the palette. Phase 14 adds search sources next to them. */
export class CommandRegistry {
  private readonly commands = new Map<string, Command>();
  private snapshot: Command[] = [];
  private readonly listeners = new Set<() => void>();

  register(command: Command): () => void {
    this.commands.set(command.id, command);
    this.emit();
    return () => {
      if (this.commands.get(command.id) === command) {
        this.commands.delete(command.id);
        this.emit();
      }
    };
  }

  registerAll(list: readonly Command[]): () => void {
    const offs = list.map((command) => this.register(command));
    return () => {
      for (const off of offs) off();
    };
  }

  list(): Command[] {
    return this.snapshot;
  }

  run(id: string): boolean {
    const command = this.commands.get(id);
    command?.run();
    return command !== undefined;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private emit() {
    this.snapshot = [...this.commands.values()];
    for (const listener of this.listeners) listener();
  }
}

export const commands = new CommandRegistry();

export function useCommandList(registry: CommandRegistry = commands): Command[] {
  return useSyncExternalStore(
    (listener) => registry.subscribe(listener),
    () => registry.list(),
  );
}

/** Registers commands while the component is mounted. */
export function useCommands(list: readonly Command[]) {
  useEffect(() => commands.registerAll(list), [list]);
}
