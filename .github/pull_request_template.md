## Description

<!-- Ce que change cette Pull Request, et pourquoi. -->

Refs: <!-- identifiant de tâche, par exemple GIT-012 -->

## Vérifications

- [ ] Commits au format Conventional Commits, en français
- [ ] `task lint` et `task test` passent (code Go et React)
- [ ] `cargo xtask lint` et `cargo xtask test` passent (code Rust) ; aucun `unsafe` hors de `nexora-platform`
- [ ] Aucun texte d'interface en dur ; clés ajoutées en anglais **et** en français
- [ ] `Documentation.md` mis à jour si le comportement change
- [ ] Aucun secret ni aucune donnée personnelle
- [ ] Toute nouvelle méthode liée valide ses entrées (`docs/SECURITY.md` régénéré par `task generate`)
- [ ] Toute nouvelle dépendance a une licence compatible (MIT, BSD, Apache-2.0, ISC, MPL-2.0, Unlicense, CC0, Unicode-3.0, zlib) ; `cargo deny check` passe pour le code Rust

## Comment tester

<!-- Étapes pour vérifier le changement. -->
