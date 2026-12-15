import { describe, expect, it } from "vitest";

import { normalize, scoreCommand } from "./score";

describe("scoreCommand", () => {
  it("prefers a word that starts with the query", () => {
    const theme = scoreCommand(["Utiliser le thème clair"], "clair");
    const shortcuts = scoreCommand(["Afficher les raccourcis clavier"], "clair");
    expect(theme).toBeGreaterThan(shortcuts);
    expect(shortcuts).toBeGreaterThan(0);
  });

  it("ignores case and accents", () => {
    expect(normalize("Thème Élevé")).toBe("theme eleve");
    expect(scoreCommand(["Paramètres"], "parametres")).toBe(1);
  });

  it("hides unrelated commands", () => {
    expect(scoreCommand(["Notes"], "git")).toBe(0);
  });
});
