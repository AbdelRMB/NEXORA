import { fireEvent, screen, waitFor } from "@testing-library/react";
import { beforeAll, describe, expect, it } from "vitest";

import { mockTerminal } from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { renderWithProviders } from "@/test/render";

import { CodeBlock } from "./CodeBlock";
import { highlight, resolveLanguage } from "./highlight";

describe("highlight", () => {
  it("resolves languages and aliases", () => {
    expect(resolveLanguage("ts")).toBe("typescript");
    expect(resolveLanguage(".PS1")).toBe("powershell");
    expect(resolveLanguage("go")).toBe("go");
    expect(resolveLanguage("brainfuck")).toBeNull();
  });

  it("colours code in both themes, line by line", async () => {
    const lines = await highlight('package main\n\nfunc main() { println("hi") }\n', "go");
    expect(lines).not.toBeNull();
    expect(lines?.[0]?.map((t) => t.content).join("")).toBe("package main");
    const keyword = lines?.[0]?.find((t) => t.content === "package");
    expect(keyword?.light).toMatch(/^#/);
    expect(keyword?.dark).toMatch(/^#/);
    expect(keyword?.light).not.toBe(keyword?.dark);
    expect(await highlight("x", "unknown-language")).toBeNull();
  });
});

describe("CodeBlock", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("shows the code as text at once, then coloured, with line numbers", async () => {
    const { container } = renderWithProviders(
      <CodeBlock
        code={"const a = 1;\nconst b = '<b>';"}
        language="ts"
        lineNumbers
        startLine={10}
      />,
    );
    // Plain text first, never parsed as HTML.
    expect(container.querySelector("pre")).toHaveTextContent("const a = 1;");
    expect(container.querySelector("b")).toBeNull();
    expect(screen.getByText("11")).toBeInTheDocument();
    await waitFor(() => {
      expect(container.querySelector('[style*="--nx-code-light"]')).not.toBeNull();
    });
    expect(container.querySelector("pre")).toHaveTextContent("const b = '<b>';");
  });

  it("copies the code", async () => {
    renderWithProviders(<CodeBlock code="go test ./..." language="bash" />);
    fireEvent.click(screen.getByRole("button", { name: "Copy the code" }));
    await waitFor(() => {
      expect(mockTerminal.clipboard).toBe("go test ./...");
    });
    expect(await screen.findByRole("button", { name: "Copied" })).toBeInTheDocument();
  });
});
