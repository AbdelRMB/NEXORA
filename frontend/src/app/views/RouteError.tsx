import { type ErrorComponentProps, useRouter } from "@tanstack/react-router";
import { useEffect } from "react";

import { reportError } from "@/shared/lib/report";
import { ErrorState } from "@/shared/ui";

/**
 * Error boundary of every route: a failing view shows this state instead of
 * blanking the window, and the error is written to the application log.
 */
export function RouteError({ error, reset }: ErrorComponentProps) {
  const router = useRouter();
  useEffect(() => {
    reportError(error, `route ${router.state.location.pathname}`);
  }, [error, router]);
  return (
    <ErrorState
      error={error}
      className="h-full"
      onRetry={() => {
        reset();
        void router.invalidate();
      }}
    />
  );
}
