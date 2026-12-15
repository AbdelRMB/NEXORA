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
  discovery: {
    all: ["discovery"] as const,
    status: () => ["discovery", "status"] as const,
    volumes: () => ["discovery", "volumes"] as const,
    roots: () => ["discovery", "roots"] as const,
    runs: () => ["discovery", "runs"] as const,
    projects: () => ["discovery", "projects"] as const,
    exclusions: () => ["discovery", "exclusions"] as const,
  },
};
