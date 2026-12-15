// Sends frontend errors to the application log (the backend redacts
// secrets). The message is limited to the error name, message and the top of
// its stack.
import { ipc } from "@/shared/lib/ipc";

const MAX_STACK_LINES = 8;

export function describeError(error: unknown): string {
  if (error instanceof Error) {
    const stack = error.stack?.split("\n").slice(0, MAX_STACK_LINES).join("\n") ?? "";
    return `${error.name}: ${error.message}${stack ? `\n${stack}` : ""}`;
  }
  return String(error);
}

export function reportError(error: unknown, context: string): void {
  void ipc.app.log("error", `${context}: ${describeError(error)}`);
}

/** Reports uncaught errors and unhandled promise rejections. */
export function installGlobalErrorReporting(): () => void {
  const onError = (event: ErrorEvent) => {
    reportError(event.error ?? event.message, "uncaught error");
  };
  const onRejection = (event: PromiseRejectionEvent) => {
    reportError(event.reason, "unhandled rejection");
  };
  window.addEventListener("error", onError);
  window.addEventListener("unhandledrejection", onRejection);
  return () => {
    window.removeEventListener("error", onError);
    window.removeEventListener("unhandledrejection", onRejection);
  };
}
