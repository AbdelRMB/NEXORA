# ADR-0002 : Wails v3 plutôt que Wails v2

- **Statut** : Remplacé par [ADR-0011](./0011-migration-rust-skia.md) et [ADR-0012](./0012-interface-gpui.md) ; Wails retiré du dépôt le 2026-12-18 (fin de la migration, MIG-141)
- **Date** : 2026-12-15
- **Tâche** : FOUND-020

## Contexte

L'application est un client desktop écrit en Go avec une interface web (WebView2 sous Windows). Wails est retenu comme framework. Deux versions majeures existent :

- **Wails v2** : stable depuis plusieurs années, une seule fenêtre, API d'exécution globale.
- **Wails v3** : version stable `v3.0.0` publiée le 26 octobre 2026 pour Windows, macOS et Linux (le support mobile reste expérimental), puis `v3.1.0`. Elle requiert Go 1.26 ou plus.

Besoins du projet : plusieurs fenêtres (tâche DS-035), événements typés entre Go et le frontend, bindings TypeScript générés, notifications système, menus et zone de notification, installateur NSIS.

## Options envisagées

1. **Wails v2** : très éprouvée, mais une seule fenêtre et pas de génération d'événements typés. Les fenêtres secondaires auraient dû être reportées.
2. **Wails v3** : multi-fenêtres, services liés, événements typés (`application.RegisterEvent`), bindings TypeScript avec interfaces, tâches de build fondées sur Task. Version stable récente, donc moins de recul.

## Décision

**Wails v3** (version figée dans `go.mod`, actuellement `v3.1.0`).

La preuve de concept est validée sous Windows : fenêtre principale, service lié `AppService.Info()`, bindings TypeScript générés et appel depuis React dans un build de production protégé par une Content Security Policy stricte.

## Conséquences

- La tâche DS-035 (fenêtres secondaires) reste planifiée en Bêta.
- Go 1.26 minimum est requis pour développer.
- Le CLI s'appelle `wails3` ; les tâches de build sont décrites dans `Taskfile.yml` et `build/`.
- La v3 publie des versions mineures fréquentes : chaque montée de version est faite dans un commit dédié `build(deps)`, après lecture des notes de version.
- Débit des événements Go → frontend mesuré le 2026-12-15 (preuve de concept jetable, Windows 11, i7-12700F, WebView2 159) : 50 000 événements émis en ~10 ms, **tous reçus** en ~1,15 s, soit **~43 000 événements par seconde** sur trois essais. L'objectif de 10 000 messages par seconde est atteint ; le transport du terminal (Phase 07, ADR-0011) devra tout de même regrouper les sorties par lots.
