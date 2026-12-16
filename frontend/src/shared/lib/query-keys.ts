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
    profiles: (projectId: string) => ["terminal", "profiles", projectId] as const,
    commands: (projectId: string) => ["terminal", "commands", projectId] as const,
    suggestedCommands: (projectId: string) => ["terminal", "suggestedCommands", projectId] as const,
    suggestedProfiles: (projectId: string) => ["terminal", "suggestedProfiles", projectId] as const,
    history: (projectId: string) => ["terminal", "history", projectId] as const,
    all: ["terminal"] as const,
    shells: () => ["terminal", "shells"] as const,
  },
  github: {
    all: ["github"] as const,
    status: () => ["github", "status"] as const,
    repositories: () => ["github", "repositories"] as const,
    project: (projectId: string) => ["github", "project", projectId] as const,
    userRepositories: () => ["github", "userRepositories"] as const,
    organizations: () => ["github", "organizations"] as const,
    collaborators: (projectId: string) => ["github", "collaborators", projectId] as const,
    attribution: (projectId: string) => ["github", "attribution", projectId] as const,
  },
  git: {
    all: ["git"] as const,
    info: () => ["git", "info"] as const,
    status: (projectId: string) => ["git", "status", projectId] as const,
    /** Everything read from one repository. */
    project: (projectId: string) => ["git", "project", projectId] as const,
    details: (projectId: string) => ["git", "project", projectId, "details"] as const,
    diff: (projectId: string, req: object) => ["git", "project", projectId, "diff", req] as const,
    images: (projectId: string, path: string, staged: boolean) =>
      ["git", "project", projectId, "images", path, staged] as const,
    warnings: (projectId: string) => ["git", "project", projectId, "warnings"] as const,
    branches: (projectId: string) => ["git", "project", projectId, "branches"] as const,
    log: (projectId: string, req: object) => ["git", "project", projectId, "log", req] as const,
    commit: (projectId: string, hash: string) =>
      ["git", "project", projectId, "commit", hash] as const,
    stashes: (projectId: string) => ["git", "project", projectId, "stashes"] as const,
    stash: (projectId: string, index: number) =>
      ["git", "project", projectId, "stash", index] as const,
  },
};
