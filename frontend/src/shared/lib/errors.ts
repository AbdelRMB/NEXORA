/** Error code used when the backend did not return a structured error. */
export const UNKNOWN_ERROR = "UNKNOWN";

/**
 * Error returned by the backend. The backend never sends user-facing text:
 * the frontend translates `code` with the `errors.<code>` key.
 */
export class AppError extends Error {
  readonly code: string;
  readonly params: Readonly<Record<string, unknown>>;
  readonly retryable: boolean;

  constructor(
    code: string,
    params: Record<string, unknown> = {},
    retryable = false,
    options?: ErrorOptions,
  ) {
    super(code, options);
    this.name = "AppError";
    this.code = code;
    this.params = params;
    this.retryable = retryable;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

/**
 * Converts anything thrown by a binding call into an AppError. Wails rejects
 * failed calls with an error whose `cause` holds the JSON of the Go error.
 */
export function toAppError(error: unknown): AppError {
  if (error instanceof AppError) {
    return error;
  }
  const cause = isRecord(error) ? error.cause : undefined;
  if (isRecord(cause) && typeof cause.code === "string") {
    return new AppError(
      cause.code,
      isRecord(cause.params) ? cause.params : {},
      cause.retryable === true,
      { cause: error },
    );
  }
  return new AppError(UNKNOWN_ERROR, {}, false, { cause: error });
}
