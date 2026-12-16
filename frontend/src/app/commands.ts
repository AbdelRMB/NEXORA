import { useRouter } from "@tanstack/react-router";
import {
  ArrowLeft,
  ArrowRight,
  Command,
  FolderGit2,
  FolderSearch,
  GitBranch,
  Keyboard,
  Monitor,
  Moon,
  Palette,
  PanelBottom,
  PanelLeft,
  PanelRight,
  RefreshCw,
  SlidersHorizontal,
  SquareTerminal,
  Sun,
} from "lucide-react";
import { useEffect, useMemo } from "react";

import { useShellDialog } from "@/app/layout/layout-store";
import { NAV_ITEMS } from "@/app/layout/nav";
import { togglePanel } from "@/app/layout/panels";
import { useBranchPicker } from "@/features/git";
import { useGoToProject } from "@/features/projects";
import { usePalette } from "@/features/search";
import { terminalManager } from "@/features/terminal";
import { type Command as AppCommand, commands } from "@/shared/commands";
import i18n from "@/shared/i18n";
import { ipc } from "@/shared/lib/ipc";
import { type ShortcutDefinition, shortcuts } from "@/shared/shortcuts";
import { useAppearance } from "@/shared/theme/appearance";
import { toast, useAppErrorHandler } from "@/shared/ui";

/** Default shortcuts of the shell. "Mod" is Ctrl on Windows and Linux. */
const NAV_SHORTCUTS: Record<string, string> = {
  dashboard: "Mod+1",
  projects: "Mod+2",
  github: "Mod+3",
  terminals: "Mod+4",
  tasks: "Mod+5",
  notes: "Mod+6",
  settings: "Mod+,",
};

/** Registers the commands and shortcuts of the shell while it is mounted. */
export function useAppCommands() {
  const router = useRouter();
  const onError = useAppErrorHandler();

  const list = useMemo(() => {
    const openDialog = useShellDialog.getState().setOpen;
    const setTheme = useAppearance.getState().setTheme;
    const go = (to: string) => () => {
      void router.navigate({ to });
    };
    const result: (AppCommand & { keys?: string })[] = [
      {
        id: "palette.open",
        titleKey: "commands:palette.open",
        groupKey: "commands:groups.general",
        icon: Command,
        keys: "Mod+K",
        run: () => {
          usePalette.getState().toggle();
        },
      },
      {
        id: "shortcuts.help",
        titleKey: "commands:shortcuts.help",
        groupKey: "commands:groups.general",
        icon: Keyboard,
        keys: "Mod+/",
        run: () => {
          openDialog("shortcuts");
        },
      },
      {
        id: "layout.toggleSidebar",
        titleKey: "commands:layout.toggleSidebar",
        groupKey: "commands:groups.layout",
        icon: PanelLeft,
        keys: "Mod+B",
        run: () => {
          togglePanel("sidebar");
        },
      },
      {
        id: "layout.toggleBottomPanel",
        titleKey: "commands:layout.toggleBottomPanel",
        groupKey: "commands:groups.layout",
        icon: PanelBottom,
        keys: "Mod+J",
        run: () => {
          togglePanel("bottom");
        },
      },
      {
        id: "layout.toggleRightPanel",
        titleKey: "commands:layout.toggleRightPanel",
        groupKey: "commands:groups.layout",
        icon: PanelRight,
        keys: "Mod+Alt+B",
        run: () => {
          togglePanel("right");
        },
      },
      {
        id: "sidebar.customize",
        titleKey: "commands:layout.customizeSidebar",
        groupKey: "commands:groups.layout",
        icon: SlidersHorizontal,
        run: () => {
          openDialog("customizeSidebar");
        },
      },
      {
        id: "theme.dark",
        titleKey: "commands:theme.dark",
        groupKey: "commands:groups.appearance",
        icon: Moon,
        run: () => {
          setTheme("dark");
        },
      },
      {
        id: "theme.light",
        titleKey: "commands:theme.light",
        groupKey: "commands:groups.appearance",
        icon: Sun,
        run: () => {
          setTheme("light");
        },
      },
      {
        id: "theme.system",
        titleKey: "commands:theme.system",
        groupKey: "commands:groups.appearance",
        icon: Monitor,
        run: () => {
          setTheme("system");
        },
      },
      ...NAV_ITEMS.map((item) => ({
        id: `nav.${item.id}`,
        titleKey: item.labelKey,
        groupKey: "commands:groups.navigation",
        icon: item.icon,
        keywords: [item.id],
        ...(NAV_SHORTCUTS[item.id] ? { keys: NAV_SHORTCUTS[item.id] } : {}),
        run: go(item.to),
      })),
      {
        id: "projects.goTo",
        titleKey: "commands:projects.goTo",
        groupKey: "commands:groups.projects",
        icon: FolderGit2,
        keys: "Mod+P",
        keywords: ["project", "open", "switch"],
        run: () => {
          useGoToProject.getState().setOpen(true);
        },
      },
      {
        id: "git.switchBranch",
        titleKey: "commands:git.switchBranch",
        groupKey: "commands:groups.git",
        icon: GitBranch,
        keys: "Mod+Shift+B",
        keywords: ["branch", "checkout", "switch"],
        run: () => {
          const match = /^\/projects\/([^/]+)/.exec(router.state.location.pathname);
          const projectId = match?.[1];
          if (projectId === undefined || projectId === "git") {
            toast.info(i18n.t("git:picker.noProject"));
            return;
          }
          useBranchPicker.getState().show(projectId);
        },
      },
      {
        id: "git.repositories",
        titleKey: "commands:git.repositories",
        groupKey: "commands:groups.git",
        icon: FolderGit2,
        keywords: ["git", "repositories", "status"],
        run: go("/projects/git"),
      },
      {
        id: "terminal.newGlobal",
        titleKey: "commands:terminal.new",
        groupKey: "commands:groups.terminal",
        icon: SquareTerminal,
        keys: "Mod+Shift+T",
        keywords: ["terminal", "shell", "console"],
        run: () => {
          terminalManager.reveal();
          void terminalManager.open();
        },
      },
      {
        id: "navigation.back",
        titleKey: "commands:navigation.back",
        groupKey: "commands:groups.navigation",
        icon: ArrowLeft,
        keys: "Alt+ArrowLeft",
        run: () => {
          router.history.back();
        },
      },
      {
        id: "navigation.forward",
        titleKey: "commands:navigation.forward",
        groupKey: "commands:groups.navigation",
        icon: ArrowRight,
        keys: "Alt+ArrowRight",
        run: () => {
          router.history.forward();
        },
      },
      {
        id: "projects.refresh",
        titleKey: "commands:projects.refresh",
        groupKey: "commands:groups.projects",
        icon: RefreshCw,
        keywords: ["scan", "github", "refresh"],
        run: () => {
          ipc.discovery.start().catch(onError);
        },
      },
      {
        id: "projects.scanFolder",
        titleKey: "commands:projects.scanFolder",
        groupKey: "commands:groups.projects",
        icon: FolderSearch,
        keywords: ["scan", "search", "folder", "drive"],
        run: () => {
          void ipc.dialogs
            .chooseFolder(i18n.t("commands:projects.scanFolderDialog"))
            .then((folder) => (folder ? ipc.discovery.scanFolder(folder) : undefined))
            .catch(onError);
        },
      },
    ];
    if (import.meta.env.DEV) {
      result.push({
        id: "dev.uiGallery",
        titleKey: "commands:dev.uiGallery",
        groupKey: "commands:groups.developer",
        icon: Palette,
        run: go("/__dev/ui"),
      });
    }
    return result;
  }, [router, onError]);

  useEffect(() => {
    const offs = list.map(({ keys, ...command }) => {
      const offCommand = commands.register({
        ...command,
        ...(keys ? { shortcutId: command.id } : {}),
      });
      if (!keys) return offCommand;
      const shortcut: ShortcutDefinition = {
        id: command.id,
        keys,
        scope: "global",
        labelKey: command.titleKey,
        run: command.run,
      };
      const offShortcut = shortcuts.register(shortcut);
      return () => {
        offCommand();
        offShortcut();
      };
    });
    return () => {
      for (const off of offs) off();
    };
  }, [list]);
}
