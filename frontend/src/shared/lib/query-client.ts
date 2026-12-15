import { QueryClient } from "@tanstack/react-query";

import { AppError } from "@/shared/lib/errors";

const MAX_RETRIES = 3;

/** Retries only the errors the backend marked as retryable. */
export function shouldRetry(failureCount: number, error: unknown): boolean {
  return error instanceof AppError && error.retryable && failureCount < MAX_RETRIES;
}

export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: { retry: shouldRetry, refetchOnWindowFocus: false },
      mutations: { retry: false },
    },
  });
}
