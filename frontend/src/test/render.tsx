import { QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import type { ReactElement } from "react";
import { expect } from "vitest";

import { TooltipProvider } from "@/shared/ui/Tooltip";
import { createTestQueryClient } from "@/test/factories";

/** Renders a component with the providers of the application. */
export function renderWithProviders(ui: ReactElement) {
  const client = createTestQueryClient();
  const user = userEvent.setup();
  const result = render(
    <QueryClientProvider client={client}>
      <TooltipProvider>{ui}</TooltipProvider>
    </QueryClientProvider>,
  );
  return { ...result, user };
}

/**
 * Runs axe-core on a rendered tree. Colour contrast is checked separately
 * (tokens.test.ts): jsdom does not compute styles.
 */
export async function expectNoA11yViolations(container: Element) {
  const results = await axe.run(container, {
    rules: { "color-contrast": { enabled: false }, region: { enabled: false } },
  });
  expect(
    results.violations.map(
      (v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.html.slice(0, 120)).join(" | ")})`,
    ),
  ).toEqual([]);
}
