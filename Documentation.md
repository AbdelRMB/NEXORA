# Documentation — NEXORA

> **Version documentée** : `0.0.0` (fondations terminées, Phase 00)
> **Dernière mise à jour** : 2026-12-15

Ce fichier décrit **ce qui existe réellement** dans le projet. Il est mis à jour à chaque changement de comportement, d'architecture, de commande, de configuration, de schéma de base, d'API interne ou de procédure.

- Vision et fonctionnalités prévues : [README.md](./README.md)
- Guide de développement : [docs/DEVELOPMENT.md](./docs/DEVELOPMENT.md)
- Architecture : [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)
- Décisions d'architecture : [docs/adr/](./docs/adr/)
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

Les fondations techniques sont en place. **Aucune fonctionnalité métier n'est implémentée** (projets, Git, GitHub, terminal…) : l'application affiche son nom, sa version et sa plateforme.

| Élément | État |
|---|---|
| Application desktop (Go + Wails v3) | Fenêtre principale qui retient sa taille et sa position ; instance unique |
| Frontend (React 19 + TypeScript strict) | Écran d'accueil minimal, traduit en anglais et en français ; Tailwind, TanStack Query |
| Base de données | SQLite créée au démarrage, migrations goose, requêtes sqlc ; une table technique (`app_meta`) |
| Paquets Go des domaines | Créés vides, avec leurs règles de dépendances |
| Qualité | golangci-lint (dont gosec), contrôle des couches, ESLint (dont textes en dur), Prettier, tests Go et Vitest |
| CI | GitHub Actions : lint, tests, fichiers générés, build Windows, analyse de secrets ; audit hebdomadaire ; Dependabot |
| Licence | PolyForm Strict 1.0.0 ; autorisation de contribution dans `CONTRIBUTING.md` |
| Langue de l'application | Anglais par défaut, traduction française complète |

## 2. Structure du dépôt

```
.
├── .github/                # CI, audit, Dependabot, modèles d'issues et de PR
├── assets.go               # Paquet racine : embarque frontend/dist dans le binaire
├── build/                  # Configuration de build Wails (config.yml, Windows, NSIS)
├── cmd/nexora/             # Point d'entrée : composition des services, fenêtre
├── docs/                   # Documentation technique et ADR
├── frontend/
│   ├── bindings/           # Bindings TypeScript générés (versionnés, vérifiés en CI)
│   └── src/
│       ├── app/            # Composant racine, styles et thème
│       ├── features/       # Fonctionnalités (vide)
│       ├── locales/en|fr/  # Traductions
│       ├── mocks/          # Backend simulé (tests et mode dev:web)
│       ├── shared/i18n/    # i18next et détection de la langue
│       ├── shared/lib/     # Client IPC, erreurs, client de requêtes
│       └── test/           # Utilitaires de test
├── internal/
│   ├── app/                # Services liés au frontend et DTO
│   ├── core/               # Informations de build
│   ├── db/                 # Connexion SQLite, migrations, requêtes, code sqlc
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
- **Frontend** : React 19, TypeScript 6 strict, Vite 8, Tailwind CSS 4 (thème par variables CSS et attribut `data-theme`), TanStack Query, i18next (format ICU). Bibliothèques installées pour les phases suivantes : TanStack Router, Zustand, Radix UI, Lucide, zod.
- **Flux IPC** : composant → `shared/lib/ipc.ts` → bindings générés → service Go. Les erreurs sont converties en `AppError` (code, paramètres, `retryable`) ; seules les erreurs `retryable` sont relancées (3 fois au plus).

Détails : [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md).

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
| `task lint` | golangci-lint, couches, ESLint, Prettier, TypeScript |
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

Aucun service ne renvoie encore d'erreur. Côté frontend, toute erreur d'appel devient un `AppError` ; un code inconnu devient `UNKNOWN`, traduit par la clé `errors.UNKNOWN`.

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
| `go test ./...` | `AppService` ; dossiers et `.env` ; état de la fenêtre (écran débranché, taille) ; ouverture de la base, migrations, requêtes, FTS5 ; contrôle des couches ; rapport de surface IPC |
| `go test -bench . ./internal/db` | Insertion (~830 ns par ligne) et recherche FTS5 (~0,3 ms sur 10 000 documents) |
| `pnpm --dir frontend test` | Langue et parité des traductions, conversion des erreurs, politique de relance, écran d'accueil |
| `task lint` | golangci-lint (gosec, depguard, revive…), `checklayers`, ESLint (`i18next/no-literal-string`, import des bindings, imports entre features), Prettier, TypeScript |

## 10. Intégration continue

| Workflow | Déclencheur | Contenu |
|---|---|---|
| `ci.yml` | Push sur `main`, Pull Request | Lint Go (Windows), lint frontend, tests Go avec `-race` (Windows bloquant, Linux indicatif), tests frontend, fichiers générés à jour, build Windows (artefact `nexora.exe`), analyse de secrets `gitleaks` |
| `audit.yml` | Chaque lundi, manuel | `govulncheck`, `go-licenses`, `pnpm audit --prod` |
| `dependabot.yml` | Hebdomadaire | Mises à jour Go, npm (délai de 7 jours) et actions GitHub |

## 11. Conventions

- Commits : [Conventional Commits 1.0.0](https://www.conventionalcommits.org/fr/v1.0.0/), en français, à l'impératif, avec `Refs: <ID>` quand une tâche de la roadmap est concernée.
- Branches : `feat/…`, `fix/…`, `docs/…`, `refactor/…`, `chore/…`, `security/…`.
- Toute modification de comportement met à jour ce fichier dans le même commit.
- Langue de l'application : anglais (source) et français. Aucun texte d'interface en dur (bloqué par ESLint) ; chaque clé existe dans les deux langues (vérifié par un test).
- Le backend ne renvoie jamais de texte destiné à l'utilisateur, seulement des codes.
- Code, identifiants, commentaires et logs : en anglais.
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

Les dépendances sont sous licences permissives (MIT, BSD, ISC, Apache-2.0, MPL-2.0…), listées dans [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md). Aucune n'est sous GPL ou AGPL.

Ce n'est pas une licence open source au sens de l'OSI.

## 13. Historique de la documentation

| Date | Version | Changement |
|---|---|---|
| 2026-12-15 | 0.0.0 | Création du fichier ; ajout de la licence et du `.gitignore` |
| 2026-12-15 | 0.0.0 | Licence remplacée par PolyForm Strict 1.0.0 ; ajout de `CONTRIBUTING.md` ; anglais défini comme langue de l'application, avec traduction française |
| 2026-12-15 | 0.0.0 | Socle de l'application : Wails v3, module Go et paquets, frontend React traduit, `AppService`, CSP, commandes Task, ADR-0001 et ADR-0002 |
| 2026-12-15 | 0.0.0 | Application renommée NEXORA ; fin de la Phase 00 : SQLite, goose et sqlc, dossiers de l'application, état de la fenêtre, instance unique, lint et règles de couches, Tailwind, ESLint, client IPC, mode `dev:web`, CI, documentation technique, ADR-0003 à 0005, licences tierces |
