import { useConsent } from "./commands";
import { terminalManager } from "./manager";

/** Forgets every terminal (tests). */
export function resetTerminals(): void {
  terminalManager.reset();
  useConsent.setState({ request: null });
}
