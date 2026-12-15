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
| `src/app` | Composant racine, styles globaux et thème |
| `src/features/<nom>` | Une fonctionnalité ; seul son `index.ts` est importable depuis l'extérieur |
| `src/shared` | Code partagé : i18n, client IPC, erreurs, client de requêtes |
| `src/locales/<langue>` | Traductions |
| `src/mocks` | Backend simulé |
| `src/test` | Utilitaires de test |

ESLint interdit les textes en dur dans le JSX, l'import direct des bindings et les imports profonds dans une autre feature.
