# ADR-0005 : Barre de titre native

- **Statut** : Accepté (reconduit dans la version Rust, [ADR-0011](./0011-migration-rust-skia.md))
- **Date** : 2026-12-15
- **Tâche** : FOUND-021

## Contexte

Une barre de titre personnalisée (fenêtre sans cadre) permet d'y placer la recherche ou les onglets, mais il faut alors réimplémenter le déplacement, les boutons, le double-clic, l'accrochage de Windows 11 (*Snap Layouts*) et l'accessibilité.

## Décision

L'application utilise la **barre de titre native** de Windows.

## Conséquences

- Le comportement Windows (accrochage, raccourcis, thème clair ou sombre, accessibilité) est obtenu sans code.
- La barre de commandes et la recherche globale sont placées dans l'interface, sous la barre de titre.
- La décision pourra être revue en Phase 01 (Design System) si la maquette l'exige ; un nouvel ADR remplacerait alors celui-ci.
