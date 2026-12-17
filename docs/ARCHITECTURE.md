# Architecture

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md), interface avec GPUI : [ADR-0012](./adr/0012-interface-gpui.md)) : ce document décrit la version actuelle (Go, Wails, React). La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

## Vue d'ensemble

```
┌──────────────────────────── WebView2 ────────────────────────────┐
│ React 19 · TanStack Query · i18next                              │
│   features/*  ──►  shared/lib/ipc.ts  ──►  bindings générés      │
└───────────────────────────────┬──────────────────────────────────┘
                                │ appels de méthodes (Wails v3)
┌───────────────────────────────▼──────────────────────────────────┐
│ internal/app       services liés, DTO, logs, pont d'événements   │
│ internal/<domaine> logique métier                                 │
│ internal/platform · db · process · secrets · jobs · settings      │
│                    infrastructure                                 │
│ internal/core      noyau partagé (erreurs, bus, chemins)          │
└──────────────────────────────────────────────────────────────────┘
                 cmd/nexora : racine de composition
```

## Couches

Décrites dans l'[ADR-0003](./adr/0003-paquets-et-couches.md). Chaque `internal/<paquet>/doc.go` déclare les paquets internes qu'il peut importer ; `scripts/checklayers` et `depguard` le vérifient.

## Démarrage

`cmd/nexora/main.go` :

1. charge `.env` (build de développement uniquement) ;
2. calcule et crée les dossiers (`platform.ResolvePaths`) ;
3. ouvre le fichier de log (`app.NewLogging`, masquage des secrets) ;
4. ouvre SQLite, sauvegarde la base si une migration est en attente et applique les migrations goose ;
5. crée le bus d'événements, charge les paramètres, construit le coffre de secrets, le `process.Runner` et le gestionnaire de tâches de fond ;
6. construit les services (`app.NewRuntime`), déclare les événements transmis au frontend et lie les services à Wails ;
7. crée la fenêtre masquée, restaure sa taille et sa position quand les écrans sont connus, puis l'affiche ; `Runtime.Ready` publie `app.ready` et lancera le travail différé.

À la fermeture, `Runtime.Shutdown` annule les tâches de fond (5 s au plus), arrête le pont d'événements et ferme le bus ; la base et le log sont fermés ensuite. Une erreur de démarrage est affichée dans une boîte de dialogue native, traduite selon la langue du système.

## Découverte des projets

```
DiscoveryService.Start ─► tâche discovery.scan (priorité basse)
  └─ discovery.Service.Run
       BuildPlan (volumes, racines, exclusions)
       walker : N travailleurs par volume ─► candidats
       reconcile : lots de 200 ou 500 ms ─► SQLite ─► discovery.projectsDiscovered
       markMissing ─► discovery.projectsMissing
       progression toutes les 250 ms ─► discovery.progress
```

Détail : [DISCOVERY.md](./DISCOVERY.md), [ADR-0006](./adr/0006-walker-maison.md).

## Statut Git

```
démarrage sans recherche ─► git.Queue.RequestAll (favoris, puis le reste, étalé)
dépôt surveillé modifié ─► git.Queue.Request (priorité favori)
lignes visibles ─► GitService.RequestStatuses ─► git.Queue.Request (priorité visible)
  └─ git.Queue : 4 lectures à la fois, la plus urgente d'abord
       git.Git.Status ─► process.Runner (git status --porcelain=v2 -z, lecture seule)
       ParseStatus ─► UpdateGitStatus (+ dernier commit si HEAD a bougé) ─► SQLite
       git.statusChanged, groupés sur 300 ms ─► invalidation dans le frontend

fin d'une recherche, bouton « Refresh » ─► GitService.Refresh ─► tâche git.status (RefreshAll)
```

`GitService.Details(projectId)` lit un seul dépôt (vue Git d'un projet). Les écritures (`Stage`, `Commit`, `Push`…) sont sérialisées par dépôt, publient `git.operationCompleted` et relisent le statut. Détail : [GIT.md](./GIT.md), [ADR-0007](./adr/0007-git-cli-uniquement.md).

## GitHub

```
GitHubService ─► github.Client : file à priorités (4), cache ETag (SQLite), limites, hors ligne
                 └─ jeton : github.Auth ◄─ coffre système (jamais la base ni l'interface)
rafraîchissement (manuel, périodique, remotes modifiés) ─► GET /repos, /branches, /compare ─► github_repositories
Repositories() : remotes (discovery) + cache GitHub + références locales ─► niveau, accès, synchronisation
```

Détail : [GITHUB_INTEGRATION.md](./GITHUB_INTEGRATION.md), [ADR-0008](./adr/0008-client-github-maison.md), [ADR-0009](./adr/0009-authentification-github.md).

## Terminal

```
TerminalManager (frontend) ─► TerminalService.Open · RunCommand · Restore ─► terminal.Manager ─► process.StartPTY (ConPTY, Job Object)
TerminalInstance (xterm.js) ◄─► stream « terminal » (trames binaires) ◄─► Manager.Serve ◄─► Session (lecture, regroupement, accusés de réception, tampon rejoué)
TerminalService ─► terminal.Store ─► SQLite (profils, commandes, historique, disposition)
```

Côté frontend, `features/terminal` garde une instance xterm.js par terminal hors des composants (`TerminalManager`) ; un store zustand décrit les onglets et leurs splits (arbre de volets). Le panneau inférieur, la vue *Terminals* et l'onglet *Terminals* d'un projet sont trois surfaces du même ensemble : une seule affiche les terminaux à la fois.

La sortie ne passe ni par le bus d'événements ni par le pont : le stream garde l'ordre, ne perd rien et ralentit le programme quand l'interface est en retard. Détail : [TERMINAL.md](./TERMINAL.md), [ADR-0010](./adr/0010-pty-et-transport-du-terminal.md).

## Flux des événements

1. Un paquet Go publie sur `core.Bus` (jamais bloquant).
2. `app.Bridge` transmet au frontend les événements de sa liste blanche ; les événements fréquents sont regroupés (au plus un envoi par période et par clé, dernier état toujours envoyé). S'il a perdu des événements, il envoie `app.resync`.
3. `frontend/src/shared/lib/events.ts` met à jour ou invalide les requêtes TanStack Query concernées.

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
| `src/shared/lib` | Client IPC, événements du backend, clés de requêtes, erreurs, remontée des erreurs vers le log |
| `src/shared/settings` | Préférences (langue, apparence) synchronisées avec les paramètres du backend |
| `src/shared/i18n` | i18next, langue, pseudo-localisation, formats `Intl` |
| `src/locales/<langue>` | Traductions, un fichier par espace de noms ([I18N.md](./I18N.md)) |
| `src/mocks` | Backend simulé |
| `src/test` | Utilitaires de test |

ESLint interdit les textes en dur dans le JSX, l'import direct des bindings (sauf `shared/lib/ipc.ts` et `shared/lib/events.ts`) et les imports profonds dans une autre feature.

## Migration vers Rust

NEXORA sera un **seul processus Rust**, sans WebView : l'interface est écrite avec **GPUI** (le framework de l'éditeur Zed) et appelle directement les domaines. Plan : `ROADMAP_MIGRATION.md`.

### Crates et couches

```
nexora-core ─► nexora-platform · nexora-process · nexora-db · nexora-secrets · nexora-settings · nexora-jobs · nexora-i18n
           ─► nexora-discovery · nexora-projects · nexora-git · nexora-github · nexora-terminal
           ─► nexora-app (services, vues, binaire nexora.exe)
GPUI ─► nexora-ui (thème, textes traduits, raccourcis) ─► nexora-widgets (composants écrits dans le projet) ─► nexora-app
```

- Les règles de couches actuelles (`scripts/checklayers`) deviennent `cargo xtask check-layers`. `nexora-ui` et `nexora-widgets` ne connaissent aucun domaine. Entre domaines, comme dans la version Go, `nexora-discovery` utilise `nexora-projects` (catalogue, marqueurs) et `nexora-git` (lecture de la configuration Git), jamais l'inverse.
- `unsafe` n'est permis que dans `nexora-platform`.
- Les services liés Wails et les bindings TypeScript disparaissent : les vues appellent les services de `nexora-app`, exécutés sur un pool de threads borné. Le pont d'événements devient un abonnement direct au bus.

### Interface

```
événement (clavier, souris, bus) ─► entités GPUI (cx.notify) ─► vues redessinées ─► mise en page (taffy interne à GPUI)
   ─► scène GPUI ─► Direct3D 11 ─► écran
```

- **Aucune image sans changement** : une vue n'est redessinée que si son état change (`cx.notify`) ; 0 % de processeur au repos.
- **Composants** : tous écrits dans le projet sur GPUI (`nexora-widgets`), sans bibliothèque tierce ; `nexora-ui` regroupe le thème, les textes traduits, les raccourcis et les outils de test.
- **Accessibilité** : rôles, noms et actions AccessKit déclarés sur les éléments GPUI, exposés à UI Automation.
- **Threads** : un thread pour l'interface ; un pool borné pour les services ; un thread de lecture par terminal ; aucun runtime async.

### Terminal

```
nexora-terminal::Session ◄─► ConPTY (Job Object)          (thread de lecture, tampon circulaire)
        │ canal borné, contrôle de flux par image affichée
        ▼
alacritty_terminal (grille VT) ─► rendu GPUI (modèle du terminal de Zed)
```

Le protocole actuel par trames (stream Wails) n'a plus de raison d'être : la sortie passe par un canal interne qui garde l'ordre, ne perd rien et ralentit le programme quand l'interface est en retard, comme aujourd'hui.
