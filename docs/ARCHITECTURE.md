# Architecture

## Vue d'ensemble

```
┌──────────────────────────── WebView2 ────────────────────────────┐
│ React 19 · TanStack Query · i18next                              │
│   features/*  ──►  shared/lib/ipc.ts  ──►  bindings générés      │
└───────────────────────────────┬──────────────────────────────────┘
                                │ appels de méthodes (Wails v3)
┌───────────────────────────────▼──────────────────────────────────┐
│ internal/app       services liés, DTO, conversion des erreurs    │
│ internal/<domaine> logique métier                                 │
│ internal/platform · db · process · secrets   infrastructure       │
│ internal/core      noyau partagé                                  │
└──────────────────────────────────────────────────────────────────┘
                 cmd/nexora : racine de composition
```

## Couches

Décrites dans l'[ADR-0003](./adr/0003-paquets-et-couches.md). Chaque `internal/<paquet>/doc.go` déclare les paquets internes qu'il peut importer ; `scripts/checklayers` et `depguard` le vérifient.

## Démarrage

`cmd/nexora/main.go` :

1. charge `.env` (build de développement uniquement) ;
2. calcule et crée les dossiers (`platform.ResolvePaths`) ;
3. ouvre SQLite et applique les migrations goose ;
4. construit les services et les lie à Wails ;
5. crée la fenêtre masquée, restaure sa taille et sa position quand les écrans sont connus, puis l'affiche.

## Flux IPC

1. Un composant appelle `ipc.<domaine>.<méthode>()` (`frontend/src/shared/lib/ipc.ts`), en général via TanStack Query.
2. `ipc` appelle le binding généré par Wails, mesure la durée en développement et convertit toute erreur en `AppError` (code, paramètres, `retryable`).
3. Le service Go valide ses entrées, appelle le domaine et renvoie un DTO de `internal/app/dto`.
4. Les textes affichés ne viennent jamais du backend : l'interface traduit les codes (`errors.<CODE>`).

En test et en mode `dev:web`, Vite remplace `shared/lib/bindings.ts` par `src/mocks/bindings.ts`.

## Frontend

| Dossier | Rôle |
|---|---|
| `src/app` | Racine, routeur, commandes et shell (`layout/`), vues (`views/`), styles globaux |
| `src/features/<nom>` | Une fonctionnalité ; seul son `index.ts` est importable depuis l'extérieur (`search` : palette de commandes) |
| `src/shared/ui` | Composants du design system, importés par `@/shared/ui` |
| `src/shared/styles` · `src/shared/theme` | Tokens de design ; thème, accent, contraste, couleurs du terminal |
| `src/shared/shortcuts` · `src/shared/commands` | Registres des raccourcis clavier et des commandes de la palette |
| `src/shared/state` | État partagé affiché par le shell (barre de statut) |
| `src/shared` (autres) | i18n, client IPC, erreurs, client de requêtes |
| `src/locales/<langue>` | Traductions, un fichier par espace de noms ([I18N.md](./I18N.md)) |
| `src/mocks` | Backend simulé |
| `src/test` | Utilitaires de test |

ESLint interdit les textes en dur dans le JSX, l'import direct des bindings et les imports profonds dans une autre feature.
