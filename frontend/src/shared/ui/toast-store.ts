import { create } from "zustand";

export type ToastTone = "success" | "error" | "info" | "progress";

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastItem {
  id: string;
  tone: ToastTone;
  /** Already translated by the caller. */
  title: string;
  description?: string | undefined;
  action?: ToastAction | undefined;
  /** 0 to 100, or null while unknown (progress toasts only). */
  progress?: number | null;
  /** Stays until dismissed. Errors and running progress toasts are persistent. */
  persistent: boolean;
}

/** At most this many toasts are visible; the oldest are dropped. */
export const MAX_TOASTS = 4;

interface ToastState {
  toasts: ToastItem[];
  push: (toast: ToastItem) => void;
  update: (id: string, patch: Partial<Omit<ToastItem, "id">>) => void;
  dismiss: (id: string) => void;
}

export const useToasts = create<ToastState>((set) => ({
  toasts: [],
  push: (toast) => {
    set((state) => ({
      toasts: [...state.toasts.filter((t) => t.id !== toast.id), toast].slice(-MAX_TOASTS),
    }));
  },
  update: (id, patch) => {
    set((state) => ({ toasts: state.toasts.map((t) => (t.id === id ? { ...t, ...patch } : t)) }));
  },
  dismiss: (id) => {
    set((state) => ({ toasts: state.toasts.filter((t) => t.id !== id) }));
  },
}));

let counter = 0;
const nextId = () => `toast-${String(++counter)}`;

interface ToastOptions {
  description?: string;
  action?: ToastAction;
  persistent?: boolean;
}

function show(tone: Exclude<ToastTone, "progress">, title: string, options: ToastOptions = {}) {
  const id = nextId();
  useToasts.getState().push({
    id,
    tone,
    title,
    description: options.description,
    action: options.action,
    persistent: options.persistent ?? tone === "error",
  });
  return id;
}

export const toast = {
  success: (title: string, options?: ToastOptions) => show("success", title, options),
  info: (title: string, options?: ToastOptions) => show("info", title, options),
  /** Errors stay until dismissed unless `persistent: false`. */
  error: (title: string, options?: ToastOptions) => show("error", title, options),
  /** A toast with a progress bar, updated by the returned handle. */
  progress(title: string, options: Omit<ToastOptions, "persistent"> = {}) {
    const id = nextId();
    const { push, update } = useToasts.getState();
    push({ id, tone: "progress", title, ...options, progress: null, persistent: true });
    return {
      id,
      update: (progress: number | null, nextTitle?: string) => {
        update(id, { progress, ...(nextTitle ? { title: nextTitle } : {}) });
      },
      done: (doneTitle?: string) => {
        update(id, {
          tone: "success",
          persistent: false,
          ...(doneTitle ? { title: doneTitle } : {}),
        });
      },
      fail: (failTitle?: string) => {
        update(id, { tone: "error", ...(failTitle ? { title: failTitle } : {}) });
      },
    };
  },
  dismiss: (id: string) => {
    useToasts.getState().dismiss(id);
  },
};
