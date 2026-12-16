import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { TECH_LOGOS } from "@/shared/ui/tech-logos";
import { TechIcon, techName } from "@/shared/ui/TechIcon";

describe("TechIcon", () => {
  it("draws the local logo of a technology", () => {
    render(<TechIcon technology="typescript" labelled size="lg" />);
    const icon = screen.getByRole("img", { name: "TypeScript" });
    expect(icon.tagName.toLowerCase()).toBe("svg");
    expect(icon).toHaveAttribute("width", "20");
    expect(icon.querySelector("path")).toHaveAttribute("d", TECH_LOGOS.typescript?.path);
  });

  it("falls back to a generic icon without a logo", () => {
    render(<TechIcon technology="rust" labelled />);
    expect(screen.getByRole("img", { name: "Rust" })).toBeInTheDocument();
  });

  it("is decorative without a label", () => {
    const { container } = render(<TechIcon technology="go" />);
    expect(container.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
  });

  it("names technologies", () => {
    expect(techName("node")).toBe("Node.js");
    expect(techName("php")).toBe("PHP");
    expect(techName("zig")).toBe("Zig");
  });

  it("only holds valid SVG paths", () => {
    for (const logo of Object.values(TECH_LOGOS)) {
      expect(logo.path).toMatch(/^[Mm][\d.\-\s,A-Za-z]*$/);
    }
  });
});
