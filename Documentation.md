# Documentation — NEXORA

> **Version documentée** : `0.0.0` (fondations et design system, phases 00 et 01)
> **Dernière mise à jour** : 2026-12-15

Ce fichier décrit **ce qui existe réellement** dans le projet. Il est mis à jour à chaque changement de comportement, d'architecture, de commande, de configuration, de schéma de base, d'API interne ou de procédure.

- Vision et fonctionnalités prévues : [README.md](./README.md)
- Guide de développement : [docs/DEVELOPMENT.md](./docs/DEVELOPMENT.md)
- Architecture : [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)
- Décisions d'architecture : [docs/adr/](./docs/adr/)
- Traductions : [docs/I18N.md](./docs/I18N.md)
- Sécurité : [docs/SECURITY.md](./docs/SECURITY.md) (mesures) et [SECURITY.md](./SECURITY.md) (signalement)
- Licence : [LICENSE](./LICENSE) ; licences tierces : [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md)

---

## Sommaire

1. [État du projet](#1-état-du-projet)
2. [Structure du dépôt](#2-structure-du-dépôt)
3. [Architecture](#3-architecture)
4. [Installation et commandes](#4-installation-et-commandes)
5. [Configuration](#5-configuration)
6. [Base de données](#6-base-de-données)
7. [API interne (services liés et événements)](#7-api-interne-services-liés-et-événements)
8. [Sécurité](#8-sécurité)
9. [Tests et qualité](#9-tests-et-qualité)
10. [Intégration continue](#10-intégration-continue)
11. [Conventions](#11-conventions)
12. [Licence](#12-licence)
13. [Historique de la documentation](#13-historique-de-la-documentation)

---

## 1. État du projet

Les fondations techniques et le design system sont en place. **Aucune fonctionnalité métier n'est implémentée** (projets, Git, GitHub, terminal…) : l'application affiche son shell (navigation, panneaux, palette de commandes, paramètres d'apparence et de langue) ; les vues des modules indiquent qu'ils ne sont pas encore disponibles.

| Élément | État |
|---|---|
| Application desktop (Go + Wails v3) | Fenêtre principale qui retient sa taille et sa position ; instance unique |
| Frontend (React 19 + TypeScript strict) | Shell d'application, routage, palette de commandes, raccourcis clavier ; tableau de bord et paramètres (langue, apparence) |
| Design system | Tokens, thèmes sombre et clair, couleur d'accent, polices embarquées, bibliothèque de composants accessibles (`shared/ui`), galerie en développement |
| Base de données | SQLite créée au démarrage, migrations goose, requêtes sqlc ; une table technique (`app_meta`) |
| Paquets Go des domaines | Créés vides, avec leurs règles de dépendances |
| Qualité | golangci-lint (dont gosec), contrôle des couches, ESLint (dont textes en dur), Prettier, tests Go et Vitest |
| CI | GitHub Actions : lint, tests, fichiers générés, build Windows, analyse de secrets ; audit hebdomadaire ; Dependabot |
| Licence | PolyForm Strict 1.0.0 ; autorisation de contribution dans `CONTRIBUTING.md` |
| Langue de l'application | Anglais par défaut, traduction française complète, changement à chaud ; contrôle `task i18n:check` et pseudo-localisation ; catalogue Go partagé |

## 2. Structure du dépôt

```
.
├── .github/                # CI, audit, Dependabot, modèles d'issues et de PR
├── assets.go               # Paquet racine : embarque frontend/dist et les traductions
├── build/                  # Configuration de build Wails (config.yml, Windows, NSIS)
├── cmd/nexora/             # Point d'entrée : composition des services, fenêtre
├── docs/                   # Documentation technique et ADR
├── frontend/
│   ├── bindings/           # Bindings TypeScript générés (versionnés, vérifiés en CI)
│   ├── public/             # theme-init.js : thème appliqué avant le premier rendu
│   ├── scripts/            # i18n-check.js (task i18n:check)
│   └── src/
│       ├── app/            # Racine, routeur, commandes du shell, styles
│       │   ├── layout/     # Shell : sidebar, barre du haut, barre de statut, panneaux
│       │   └── views/      # Tableau de bord, paramètres, vues provisoires, galerie (dev)
│       ├── features/
│       │   └── search/     # Palette de commandes
│       ├── locales/en|fr/  # Traductions, un fichier par espace de noms
│       ├── mocks/          # Backend simulé (tests et mode dev:web)
│       ├── shared/commands/   # Registre des commandes
│       ├── shared/i18n/    # i18next, langue, pseudo-localisation, formats Intl
│       ├── shared/lib/     # Client IPC, erreurs, client de requêtes
│       ├── shared/shortcuts/  # Registre des raccourcis clavier
│       ├── shared/state/   # État affiché dans la barre de statut
│       ├── shared/styles/  # Tokens de design (variables CSS)
│       ├── shared/theme/   # Thème, accent, contraste, couleurs du terminal
│       ├── shared/ui/      # Composants partagés
│       └── test/           # Configuration et utilitaires de test
├── internal/
│   ├── app/                # Services liés au frontend et DTO
│   ├── core/               # Informations de build
│   ├── db/                 # Connexion SQLite, migrations, requêtes, code sqlc
│   ├── i18n/               # Catalogue de traductions pour les textes natifs
│   ├── platform/           # Dossiers de l'application, .env de dev, état de la fenêtre
│   └── …                   # Paquets des domaines, vides (doc.go)
├── scripts/
│   ├── checklayers/        # Vérifie les dépendances entre paquets
│   ├── ipcsurface/         # Génère la liste des méthodes liées dans docs/SECURITY.md
│   └── tools/              # Installe sqlc et golangci-lint (versions et SHA-256 épinglés)
├── .env.example            # Variables de développement
├── .golangci.yml           # Configuration du lint Go
├── CHANGELOG.md · CONTRIBUTING.md · SECURITY.md · THIRD_PARTY_NOTICES.md
├── Documentation.md        # Ce fichier
├── go.mod / go.sum         # Module Go `github.com/AbdelRMB/NEXORA`
├── LICENSE · README.md
├── sqlc.yaml               # Configuration de sqlc
└── Taskfile.yml            # Commandes du projet
```

## 3. Architecture

- **Couches** ([ADR-0003](./docs/adr/0003-paquets-et-couches.md)) : `core` → infrastructure (`platform`, `db`, `process`, `secrets`) → domaines → `app` (services liés). Chaque `doc.go` déclare les paquets internes qu'il peut importer.
- **Racine de composition** : `cmd/nexora`. Démarrage : `.env` (build de dev uniquement) → dossiers → base et migrations → services → fenêtre.
- **Framework desktop** : Wails v3.1.0 ([ADR-0002](./docs/adr/0002-wails-v3.md)), barre de titre native ([ADR-0005](./docs/adr/0005-barre-de-titre.md)), WebView2.
- **Fenêtre** : 1280 × 800 au premier lancement, minimum 1024 × 640. Taille, position et état maximisé sont enregistrés à la fermeture et restaurés au lancement ; si l'écran d'origine n'est plus branché, la fenêtre est recentrée sur l'écran principal.
- **Instance unique** : lancer l'application une seconde fois met la première au premier plan.
- **Frontend** : React 19, TypeScript 6 strict, Vite 8, Tailwind CSS 4, TanStack Query et Router, Zustand, Radix UI, Lucide, cmdk, dnd-kit, react-resizable-panels, TanStack Virtual, i18next (format ICU). zod est installé pour les phases suivantes.
- **Flux IPC** : composant → `shared/lib/ipc.ts` → bindings générés → service Go. Les erreurs sont converties en `AppError` (code, paramètres, `retryable`) ; seules les erreurs `retryable` sont relancées (3 fois au plus).

Détails : [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md).

### Design system

- **Tokens** (`shared/styles/tokens.css`) : couleurs sémantiques (`bg`, `bg-subtle`, `bg-elevated`, `surface`, `border`, `text`, `text-muted`, `text-faint`, `accent`, `success`, `warning`, `danger`, `info`), couleurs Git (`git-added`, `git-modified`, `git-deleted`, `git-renamed`, `git-untracked`, `git-conflict`, `git-ignored`), états de synchronisation, 16 couleurs ANSI par thème, rayons (4/6/8 px), ombres, couches (z-index), durées d'animation (100/150/250 ms). Tailwind les expose en utilitaires (`bg-surface`, `text-muted`…) ; aucun composant n'utilise de couleur brute.
- **Thèmes** : sombre (par défaut), clair, ou celui du système (suivi en direct). Couleur d'accent : 6 préréglages ou une couleur libre ; le texte posé dessus (noir ou blanc) est choisi pour rester lisible. Contraste WCAG AA vérifié par un test sur les textes principaux des deux thèmes. `public/theme-init.js` applique le thème avant le premier rendu (pas de flash). L'option « Réduire les animations » et `prefers-reduced-motion` ramènent les durées à 0.
- **Typographie** : Inter (interface) et JetBrains Mono (code), embarquées ; échelle dense 11/12/13/14/16/20 px.
- **Composants** (`shared/ui`, importés par `@/shared/ui`) : `Icon`, `Button`, `IconButton`, `Input`, `Textarea`, `SearchInput`, `NumberInput`, `Field`, `Select`, `Combobox`, `MultiSelect`, `Checkbox`, `RadioGroup`, `Switch`, `Slider`, `SegmentedControl`, `Dialog`, `ConfirmDialog`, `DropdownMenu`, `ContextMenu`, `Tooltip`, `Tabs`, `TabBar` (onglets fermables et réordonnables), `Badge`, `Tag`, `Kbd`, `KbdSequence`, `Avatar`, `StatusDot`, `Spinner`, `Skeleton`, `ProgressBar`, `Toaster` et `toast`, `EmptyState`, `ErrorState`, `OfflineBanner`, `RelativeTime`, `DataList` (liste virtualisée : tri, sélection multiple, clavier, colonnes redimensionnables, regroupement), `TreeView` (arbre virtualisé, chargement paresseux). Ils reposent sur Radix UI et sont utilisables entièrement au clavier.
- **`ConfirmDialog`** : obligatoire pour les opérations destructrices. Il liste les conséquences, donne le focus initial à « Annuler » et peut exiger la saisie d'un texte (nom de branche…).
- **Galerie** : `/__dev/ui` (commande « Open component gallery »), dans les deux thèmes, en build de développement uniquement ; elle est retirée des builds de production.

### Shell de l'application

- **Disposition** : barre du haut (espace de travail provisoire, fil d'Ariane, déclencheur de la palette, boutons des panneaux, état GitHub, notifications), barre latérale, zone centrale, panneau inférieur (terminaux, Phase 05) et panneau de détails à droite, barre de statut (projet actif et branche, terminaux, progression de la découverte, tâches de fond, zone réservée aux extensions). Les panneaux sont redimensionnables et repliables ; la barre latérale se replie en icônes. Les valeurs affichées dans la barre de statut viennent de `shared/state/status.ts`, alimenté par les modules à venir.
- **Barre latérale** : Dashboard, Projects, GitHub, Terminals, Tasks, Notes, Snippets, Environments, Search, Extensions, Settings. L'ordre et les entrées masquées se règlent dans « Personnaliser la barre latérale » (glisser-déposer ou clavier) ou par clic droit. Settings ne peut pas être masqué.
- **Routage** (TanStack Router, historique par `#`) : `/dashboard`, `/projects`, `/projects/$projectId` et ses sections (`git`, `github`, `terminals`, `tasks`, `notes`), `/github`, `/terminals`, `/tasks`, `/notes`, `/snippets`, `/environments`, `/search`, `/extensions`, `/settings/general`, `/settings/appearance`. La dernière route est rouverte au lancement. Fondu de 150 ms entre les vues.
- **Raccourcis** (`shared/shortcuts`) : registre central avec portées (`global`, `view`, `dialog`, `terminal`), combinaisons à accords (`Ctrl+K Ctrl+S`), détection des conflits, touches physiques (indépendantes de la disposition AZERTY ou QWERTY). Dans un terminal, seules la palette, l'aide et le panneau inférieur restent actifs. Les raccourcis s'affichent dans les menus et les info-bulles.

| Raccourci | Action |
|---|---|
| `Ctrl+K` | Palette de commandes |
| `Ctrl+/` | Liste des raccourcis |
| `Ctrl+B` · `Ctrl+J` · `Ctrl+Alt+B` | Barre latérale · panneau inférieur · panneau de détails |
| `Ctrl+1` à `Ctrl+6` | Dashboard, Projects, GitHub, Terminals, Tasks, Notes |
| `Ctrl+,` | Settings |

- **Palette de commandes** (`features/search`) : commandes de navigation, de disposition et d'apparence, regroupées ; recherche sans tenir compte des accents. Les sources de recherche (projets, fichiers, notes) arrivent en Phase 14.

## 4. Installation et commandes

Installation complète et dépannage : [docs/DEVELOPMENT.md](./docs/DEVELOPMENT.md).

| Outil | Version |
|---|---|
| Go | 1.26 minimum (toolchain 1.27.5) |
| Node.js / pnpm | 24 ou plus / 10 |
| `wails3` · `goose` | v3.1.0 · v3.30.2 (`go install`, via `task tools`) |
| `sqlc` · `golangci-lint` | 1.31.1 · 2.16.0 (binaires vérifiés par SHA-256, via `task tools`) |
| Task | v3 |

| Commande | Effet |
|---|---|
| `task tools` | Installe les outils aux versions épinglées |
| `task doctor` | Vérifie Go, Node, pnpm, Git, Wails et WebView2 |
| `task dev` | Application avec rechargement à chaud ; lit `.env` |
| `task dev:web` | Interface seule dans un navigateur, backend simulé |
| `task build` | `bin/nexora.exe`, version et commit injectés |
| `task run` · `task package` | Lance le binaire · crée l'installateur NSIS |
| `task generate` | Bindings TypeScript, code sqlc, surface IPC |
| `task migrate:new -- <nom>` | Crée une migration SQL numérotée |
| `task fmt` | Formate le Go (gofumpt, goimports) et le frontend (Prettier) |
| `task lint` | golangci-lint, couches, ESLint, Prettier, TypeScript, traductions |
| `task i18n:check` | Traductions complètes, arguments ICU cohérents, aucune clé inconnue ou inutilisée |
| `task test` · `task test:integration` | Tests Go et frontend · tests Go avec le tag `integration` |
| `task licenses` | Vérifie les licences des dépendances Go |

Les dépendances npm publiées depuis moins de 7 jours sont refusées (`frontend/.npmrc`).

## 5. Configuration

### Dossiers de l'application

| Contenu | Emplacement (Windows) |
|---|---|
| Base `nexora.db`, état de la fenêtre `window.json` | `%APPDATA%\NEXORA\data\` |
| Sauvegardes (prévu) | `%APPDATA%\NEXORA\backups\` |
| Logs (prévu) | `%LOCALAPPDATA%\NEXORA\logs\` |
| Cache (prévu) | `%LOCALAPPDATA%\NEXORA\cache\` |

Les dossiers sont créés au démarrage avec des droits réservés à l'utilisateur.

### Variables d'environnement

| Variable | Lue par | Effet |
|---|---|---|
| `NEXORA_DATA_DIR` | Toutes les versions | Place `data`, `backups`, `logs` et `cache` dans ce dossier |
| `NEXORA_GITHUB_CLIENT_ID` | Build (`task build`) | Injecté dans le binaire ; pas encore utilisé |

En développement (`task dev`, tag `dev`), le fichier `.env` est chargé sans écraser les variables déjà définies (modèle : `.env.example`). Les builds de release ignorent `.env`. Les autres variables de `.env.example` sont réservées aux phases suivantes.

### Préférences de l'interface

Enregistrées par la WebView dans son stockage local (conservé entre les lancements), en attendant le module de paramètres (Phase 02) :

| Clé | Contenu |
|---|---|
| `nexora.appearance` | Thème, couleur d'accent, réduction des animations |
| `nexora.language` | Langue choisie (`system` par défaut : langue du système si elle est disponible, sinon anglais) |
| `nexora.sidebar` | Ordre et entrées masquées de la barre latérale |
| `nexora.layout.main` · `nexora.layout.workspace` | Tailles et état replié des panneaux |
| `nexora.lastRoute` | Dernière vue ouverte |

### Fichiers de build

| Fichier | Contenu |
|---|---|
| `build/config.yml` | Nom (`NEXORA`), identifiant (`com.nexora.app`), mode dev |
| `build/windows/info.json` | Informations de version du `.exe` |
| `build/windows/wails.exe.manifest` | DPI `PerMonitorV2`, `longPathAware`, `asInvoker` |
| `internal/core/version.go` | `Version`, `Commit`, `GitHubClientID`, remplacés au build par `-ldflags -X` |

## 6. Base de données

- **Fichier** : `nexora.db` (voir section 5). Pilote `modernc.org/sqlite` (Go pur), WAL, clés étrangères actives, `busy_timeout` 5 s ([ADR-0004](./docs/adr/0004-sqlite-goose-sqlc.md)).
- **Migrations** : `internal/db/migrations`, embarquées et appliquées au démarrage par goose.
- **Requêtes** : `internal/db/queries`, compilées par sqlc dans `internal/db/sqlc`.

| Migration | Contenu |
|---|---|
| `00001_init.sql` | Table `app_meta` (`key`, `value`, `updated_at`) |

| Requête | Effet |
|---|---|
| `GetMeta` | Lit une valeur de `app_meta` |
| `SetMeta` | Crée ou met à jour une valeur |

## 7. API interne (services liés et événements)

### Services liés

| Service | Méthode | Retour | Description |
|---|---|---|---|
| `AppService` | `Info()` | `dto.AppInfo` | Version, commit, système, architecture, version de Go, dossiers |

`dto.AppInfo` : `version`, `commit`, `os`, `arch`, `goVersion`, `paths` (`data`, `logs`, `cache`).

La liste de référence est générée dans [docs/SECURITY.md](./docs/SECURITY.md#surface-ipc).

### Événements

Aucun événement pour l'instant.

### Erreurs

Aucun service ne renvoie encore d'erreur. Côté frontend, toute erreur d'appel devient un `AppError` ; un code inconnu devient `UNKNOWN`. Le message affiché vient de la clé `common:errors.<CODE>` (`useErrorMessage`, `ErrorState`).

## 8. Sécurité

Résumé ; détail dans [docs/SECURITY.md](./docs/SECURITY.md).

- Un seul service lié, sans entrée ni accès aux fichiers ou aux processus ; la liste des méthodes liées est vérifiée en CI.
- Content Security Policy stricte dans les builds de production.
- Jamais d'élévation de privilèges ; dossiers de données en `0700`.
- `.env` lu uniquement en développement.
- Chaîne d'approvisionnement : délai de 7 jours pour npm, outils binaires vérifiés par SHA-256, `gosec`, `govulncheck`, `pnpm audit`, `gitleaks`, Dependabot.

## 9. Tests et qualité

| Commande | Portée |
|---|---|
| `go test ./...` | `AppService` ; catalogue de traductions Go ; dossiers et `.env` ; état de la fenêtre (écran débranché, taille) ; ouverture de la base, migrations, requêtes, FTS5 ; contrôle des couches ; rapport de surface IPC |
| `go test -bench . ./internal/db` | Insertion (~830 ns par ligne) et recherche FTS5 (~0,3 ms sur 10 000 documents) |
| `pnpm --dir frontend test` | Shell (navigation, version, palette, raccourcis, dernière route, routes de projet, barre latérale) ; composants (clavier, focus, accessibilité axe-core) ; registre des raccourcis (portées, accords, conflits) ; persistance de la barre latérale ; contraste AA des tokens ; formats `Intl` ; parité des traductions et pseudo-localisation ; erreurs et relances |
| `task lint` | golangci-lint (gosec, depguard, revive…), `checklayers`, ESLint (`i18next/no-literal-string`, import des bindings, imports entre features), Prettier, TypeScript, `task i18n:check` |

## 10. Intégration continue

| Workflow | Déclencheur | Contenu |
|---|---|---|
| `ci.yml` | Push sur `main`, Pull Request | Lint Go (Windows), lint frontend (dont `i18n:check`), tests Go avec `-race` (Windows bloquant, Linux indicatif), tests frontend, fichiers générés à jour, build Windows (artefact `nexora.exe`), analyse de secrets `gitleaks` |
| `audit.yml` | Chaque lundi, manuel | `govulncheck`, `go-licenses`, `pnpm audit --prod` |
| `dependabot.yml` | Hebdomadaire | Mises à jour Go, npm (délai de 7 jours) et actions GitHub |

## 11. Conventions

- Commits : [Conventional Commits 1.0.0](https://www.conventionalcommits.org/fr/v1.0.0/), en français, à l'impératif, avec `Refs: <ID>` quand une tâche de la roadmap est concernée.
- Branches : `feat/…`, `fix/…`, `docs/…`, `refactor/…`, `chore/…`, `security/…`.
- Toute modification de comportement met à jour ce fichier dans le même commit.
- Langue de l'application : anglais (source) et français. Aucun texte d'interface en dur (bloqué par ESLint) ; chaque clé existe dans les deux langues et est utilisée (`task i18n:check`). Règles : [docs/I18N.md](./docs/I18N.md).
- Le backend ne renvoie jamais de texte destiné à l'utilisateur, seulement des codes.
- Code, identifiants, commentaires et logs : en anglais.
- Les vues sont construites avec `@/shared/ui` et les tokens de design, sans couleur brute ni CSS propre.
- Les composants appellent le backend par `shared/lib/ipc.ts` uniquement ; une feature n'est importée que par son `index`.
- Une décision d'architecture = un ADR dans `docs/adr/`.
- Fins de ligne LF (`.gitattributes`, `.editorconfig`).

## 12. Licence

Le projet est distribué sous la **PolyForm Strict License 1.0.0** (texte officiel non modifié dans [LICENSE](./LICENSE), source : <https://polyformproject.org/licenses/strict/1.0.0>) :

- utilisation autorisée à des fins non commerciales ;
- consultation du code source autorisée ;
- modification, travaux dérivés et distribution interdits ;
- usage commercial soumis à une licence écrite du titulaire.

[CONTRIBUTING.md](./CONTRIBUTING.md) accorde une autorisation supplémentaire : forker et modifier le logiciel **uniquement** pour proposer une Pull Request au dépôt officiel. Le contributeur accorde au titulaire une licence sur sa contribution.

Les dépendances sont sous licences permissives (MIT, BSD, ISC, Apache-2.0, MPL-2.0…), listées dans [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md). Aucune n'est sous GPL ou AGPL. Les polices Inter et JetBrains Mono sont sous SIL Open Font License 1.1, qui autorise leur intégration dans l'application.

Ce n'est pas une licence open source au sens de l'OSI.

## 13. Historique de la documentation

| Date | Version | Changement |
|---|---|---|
| 2026-12-15 | 0.0.0 | Création du fichier ; ajout de la licence et du `.gitignore` |
| 2026-12-15 | 0.0.0 | Licence remplacée par PolyForm Strict 1.0.0 ; ajout de `CONTRIBUTING.md` ; anglais défini comme langue de l'application, avec traduction française |
| 2026-12-15 | 0.0.0 | Socle de l'application : Wails v3, module Go et paquets, frontend React traduit, `AppService`, CSP, commandes Task, ADR-0001 et ADR-0002 |
| 2026-12-15 | 0.0.0 | Application renommée NEXORA ; fin de la Phase 00 : SQLite, goose et sqlc, dossiers de l'application, état de la fenêtre, instance unique, lint et règles de couches, Tailwind, ESLint, client IPC, mode `dev:web`, CI, documentation technique, ADR-0003 à 0005, licences tierces |
| 2026-12-15 | 0.0.0 | Phase 01 : design system (tokens, thèmes, accent, polices, composants), shell de l'application, routage, raccourcis, palette de commandes, paramètres de langue et d'apparence, `task i18n:check`, pseudo-localisation, catalogue de traductions Go, `docs/I18N.md` |
