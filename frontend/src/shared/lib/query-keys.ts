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
};
