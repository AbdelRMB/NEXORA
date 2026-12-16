// Query keys of every backend resource, by domain. Always build keys here so
// that event handlers invalidate exactly what a query cached.
export const queryKeys = {
  app: {
    all: ["app"] as const,
    info: () => ["app", "info"] as const,
  },
  settings: {
    all: ["settings"] as const,
  },
  jobs: {
    all: ["jobs"] as const,
  },
  backups: {
    all: ["backups"] as const,
  },
  discovery: {
    all: ["discovery"] as const,
    status: () => ["discovery", "status"] as const,
    volumes: () => ["discovery", "volumes"] as const,
    roots: () => ["discovery", "roots"] as const,
    runs: () => ["discovery", "runs"] as const,
    exclusions: () => ["discovery", "exclusions"] as const,
    ignored: () => ["discovery", "ignored"] as const,
  },
  projects: {
    all: ["projects"] as const,
    list: (filter: object) => ["projects", "list", filter] as const,
    pages: (filter: object) => ["projects", "pages", filter] as const,
    detail: (id: string) => ["projects", "detail", id] as const,
    activity: (id: string) => ["projects", "activity", id] as const,
    tags: () => ["projects", "tags"] as const,
    editors: () => ["projects", "editors"] as const,
  },
  terminal: {
    all: ["terminal"] as const,
    shells: () => ["terminal", "shells"] as const,
  },
  git: {
    all: ["git"] as const,
    info: () => ["git", "info"] as const,
    status: (projectId: string) => ["git", "status", projectId] as const,
  },
};
