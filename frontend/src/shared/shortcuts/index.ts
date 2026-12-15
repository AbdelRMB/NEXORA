import { useEffect, useSyncExternalStore } from "react";

import {
  type ShortcutDefinition,
  type ShortcutRegistry,
  shortcuts,
  type ShortcutScope,
} from "@/shared/shortcuts/registry";

export * from "@/shared/shortcuts/keys";
export * from "@/shared/shortcuts/registry";

/** Registers a shortcut while the component is mounted. */
export function useShortcut(definition: ShortcutDefinition | null) {
  const { id, keys, scope, labelKey, allowInInput } = definition ?? {};
  const run = definition?.run;
  useEffect(() => {
    if (!id || !keys || !scope || !labelKey || !run) return;
    return shortcuts.register({
      id,
      keys,
      scope,
      labelKey,
      run,
      ...(allowInInput ? { allowInInput } : {}),
    });
  }, [id, keys, scope, labelKey, run, allowInInput]);
}

export function useShortcutList(registry: ShortcutRegistry = shortcuts): ShortcutDefinition[] {
  return useSyncExternalStore(
    (listener) => registry.subscribe(listener),
    () => registry.list(),
  );
}

/** Keys of a registered shortcut, to show them in menus and tooltips. */
export function useShortcutKeys(id: string): string | undefined {
  const list = useShortcutList();
  return list.find((shortcut) => shortcut.id === id)?.keys;
}

function isTextField(element: Element | null): boolean {
  if (!(element instanceof HTMLElement)) return false;
  return (
    element.isContentEditable ||
    element instanceof HTMLTextAreaElement ||
    (element instanceof HTMLInputElement &&
      !["checkbox", "radio", "button", "submit", "range", "color"].includes(element.type))
  );
}

/** Active scopes from the focused element: a dialog or the terminal narrows them. */
export function activeScopes(element: Element | null): ShortcutScope[] {
  if (element?.closest('[role="dialog"], [role="alertdialog"]')) return ["dialog"];
  if (element?.closest('[data-shortcut-scope="terminal"]')) return ["global", "terminal"];
  return ["global", "view"];
}

/** Listens to the keyboard for the whole window. Mounted once by the shell. */
export function useKeyboardShortcuts(registry: ShortcutRegistry = shortcuts) {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing) return;
      const target = document.activeElement;
      if (registry.handle(event, activeScopes(target), isTextField(target))) {
        event.preventDefault();
        event.stopPropagation();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [registry]);
}
