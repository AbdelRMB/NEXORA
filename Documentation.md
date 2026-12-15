# Documentation — Dev Workspace

> **Version documentée** : `0.0.0` (socle de l'application, Phase 00 en cours)
> **Dernière mise à jour** : 2026-12-15

Ce fichier décrit **ce qui existe réellement** dans le projet. Il est mis à jour à chaque changement de comportement, d'architecture, de commande, de configuration, de schéma de base, d'API interne ou de procédure.

- Vision et fonctionnalités prévues : [README.md](./README.md)
- Décisions d'architecture : [docs/adr/](./docs/adr/)
- Licence : [LICENSE](./LICENSE)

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
9. [Tests](#9-tests)
10. [Conventions](#10-conventions)
11. [Licence](#11-licence)
12. [Historique de la documentation](#12-historique-de-la-documentation)

---

## 1. État du projet

Le socle technique existe : une application Wails v3 qui démarre sous Windows et affiche son nom, sa version et sa plateforme. **Aucune fonctionnalité métier n'est implémentée** (projets, Git, GitHub, terminal…).

| Élément | État |
|---|---|
| Application desktop (Go + Wails v3) | Fenêtre principale et service `AppService` |
| Frontend (React 19 + TypeScript strict) | Écran d'accueil minimal, traduit en anglais et en français |
| Paquets Go des domaines | Créés vides, avec leur `doc.go` |
| Base de données | Non commencée |
| CI | Non configurée |
| Lint Go (`golangci-lint`) | Non configuré |
| Licence | `LICENSE` : PolyForm Strict 1.0.0 ; autorisation de contribution dans `CONTRIBUTING.md` |
| Langue de l'application | Anglais par défaut, traduction française complète |

## 2. Structure du dépôt

```
.
├── assets.go               # Paquet racine : embarque frontend/dist dans le binaire
├── build/                  # Configuration de build Wails
│   ├── appicon.png         # Icône source (provisoire)
│   ├── config.yml          # Identité de l'application et mode dev
│   ├── Taskfile.yml        # Tâches communes (frontend, bindings, icônes)
│   └── windows/            # Icône, manifest, infos de version, installateur NSIS
├── cmd/devworkspace/       # Point d'entrée et composition des services
├── docs/adr/               # Décisions d'architecture
├── frontend/               # Interface React
│   ├── bindings/           # Bindings TypeScript générés (non versionnés)
│   └── src/
│       ├── app/            # Composant racine et styles
│       ├── locales/en|fr/  # Fichiers de traduction (un JSON par espace de noms)
│       ├── shared/i18n/    # Initialisation d'i18next et détection de la langue
│       ├── shared/lib/     # Client IPC (seul point d'accès aux bindings)
│       └── test/           # Configuration des tests
├── internal/               # Paquets Go (voir section 3)
├── .editorconfig
├── .gitattributes          # Fins de ligne LF dans le dépôt
├── .gitignore              # Exclut ROADMAP.md, les secrets, les builds et les fichiers générés
├── CONTRIBUTING.md
├── Documentation.md        # Ce fichier
├── go.mod / go.sum         # Module Go `github.com/AbdelRMB/NEXORA`
├── LICENSE                 # PolyForm Strict License 1.0.0
├── README.md
└── Taskfile.yml            # Commandes du projet
```

## 3. Architecture

- **Backend** : Go, module `github.com/AbdelRMB/NEXORA`. Le paquet `cmd/devworkspace` est la racine de composition : il construit chaque service et le transmet à Wails. Aucun état global.
- **Paquets** : `internal/` contient un paquet par domaine. Chaque `doc.go` décrit sa responsabilité et les paquets internes qu'il a le droit d'importer. Seul `internal/app` contient du code pour l'instant.
  - Noyau : `core`.
  - Infrastructure : `platform`, `db`, `process`, `secrets`.
  - Domaines : `discovery`, `projects`, `git`, `github`, `terminal`, `knowledge`, `environments`, `files`, `search`, `workspaces`, `notifications`, `plugins`, `monitoring`, `settings`, `updates`.
  - Services liés au frontend : `app`, avec les objets de transfert dans `app/dto`.
- **Framework desktop** : Wails v3.1.0 ([ADR-0002](./docs/adr/0002-wails-v3.md)), WebView2 sous Windows.
- **Frontend** : React 19, TypeScript 7 en mode strict, Vite 8. Les composants n'importent jamais `frontend/bindings` directement : ils passent par `src/shared/lib/ipc.ts`.
- **Traduction** : i18next avec le format ICU (`i18next-icu`). L'anglais est la langue source ; la langue de démarrage est la première langue du système prise en charge, sinon l'anglais.
- **Fenêtre** : 1280 × 800 au démarrage, taille minimale 1024 × 640.

## 4. Installation et commandes

### Prérequis

| Outil | Version testée |
|---|---|
| Go | 1.26 minimum (testé avec 1.27.5) |
| Wails CLI | `wails3` v3.1.0 : `go install github.com/wailsapp/wails/v3/cmd/wails3@v3.1.0` |
| Task | v3 : `go install github.com/go-task/task/v3/cmd/task@latest` |
| Node.js | 26 |
| pnpm | 10 |
| WebView2 | Fourni avec Windows 11 |

### Commandes

| Commande | Effet |
|---|---|
| `task dev` | Lance l'application en mode développement (rechargement à chaud) |
| `task build` | Construit `bin/devworkspace.exe` (frontend, bindings, icône, manifest) |
| `task run` | Lance le binaire construit |
| `task package` | Crée l'installateur NSIS (nécessite `makensis`) |
| `task generate` | Régénère les bindings TypeScript depuis les services Go |
| `task test` | Tests Go et frontend |
| `task lint` | `go vet` et vérification des types TypeScript |
| `task doctor` | Vérifie l'environnement de développement |

### Dépendances frontend

`frontend/.npmrc` impose `minimum-release-age=10080` : pnpm refuse toute version publiée depuis moins de 7 jours, pour limiter le risque de paquet compromis. Les plages de versions de `package.json` sont larges (`^majeure.0.0`) pour que pnpm choisisse la version la plus récente qui respecte ce délai.

## 5. Configuration

| Fichier | Contenu |
|---|---|
| `build/config.yml` | Nom (`Dev Workspace`), identifiant (`com.devworkspace.app`), version, réglages du mode dev |
| `build/windows/info.json` | Informations de version du fichier `.exe` |
| `build/windows/wails.exe.manifest` | DPI `PerMonitorV2`, chemins longs (`longPathAware`), exécution sans élévation (`asInvoker`) |
| `internal/core/version.go` | `Version` et `Commit`, remplaçables au build par `-ldflags -X` |

Aucune variable d'environnement n'est lue pour l'instant.

## 6. Base de données

Aucun schéma ni migration pour l'instant.

## 7. API interne (services liés et événements)

### Services liés

| Service | Méthode | Retour | Description |
|---|---|---|---|
| `AppService` | `Info()` | `dto.AppInfo` | Version, commit, système, architecture et version de Go |

`dto.AppInfo` : `version`, `commit`, `os`, `arch`, `goVersion` (toutes des chaînes).

### Événements

Aucun événement pour l'instant.

## 8. Sécurité

- **Surface IPC** : un seul service lié (`AppService`), sans entrée utilisateur ni accès aux fichiers ou aux processus.
- **Content Security Policy** injectée dans les builds de production : `default-src 'self'`, `script-src 'self'`, pas de `unsafe-eval`, `object-src 'none'`, `frame-ancestors 'none'`. Les styles en ligne restent autorisés (`style-src 'self' 'unsafe-inline'`). Elle n'est pas appliquée en mode développement, où Vite injecte des scripts en ligne.
- **Manifest Windows** : l'application ne demande jamais d'élévation (`asInvoker`).
- **Dépendances npm** : délai minimal de 7 jours avant installation d'une nouvelle version (section 4).

## 9. Tests

| Commande | Portée |
|---|---|
| `go test ./...` | `AppService.Info()` |
| `pnpm --dir frontend test` (Vitest, jsdom) | Détection de la langue ; mêmes clés de traduction en anglais et en français ; affichage de la version et de l'erreur dans l'écran d'accueil |

## 10. Conventions

- Commits : [Conventional Commits 1.0.0](https://www.conventionalcommits.org/fr/v1.0.0/), format `<type>(<portée>): <description>`, en français, à l'impératif.
- Branches : `feat/…`, `fix/…`, `docs/…`, `refactor/…`, `chore/…`, `security/…`.
- Toute modification de comportement met à jour ce fichier dans le même commit.
- Langue de l'application : anglais (langue source), traduite en français. Aucun texte d'interface en dur ; toute nouvelle clé de traduction est ajoutée en anglais et en français dans le même commit. Un test vérifie que chaque langue a exactement les clés anglaises.
- Code, identifiants, commentaires de code et logs : en anglais.
- Décisions d'architecture : un ADR par décision dans `docs/adr/` ([ADR-0001](./docs/adr/0001-enregistrer-les-decisions.md)).
- Fins de ligne : LF (`.gitattributes`, `.editorconfig`).

## 11. Licence

Le projet est distribué sous la **PolyForm Strict License 1.0.0** (texte officiel non modifié dans [LICENSE](./LICENSE), source : <https://polyformproject.org/licenses/strict/1.0.0>) :

- utilisation autorisée à des fins non commerciales ;
- consultation du code source autorisée ;
- modification, travaux dérivés et distribution interdits ;
- usage commercial soumis à une licence écrite du titulaire.

[CONTRIBUTING.md](./CONTRIBUTING.md) accorde une autorisation supplémentaire : forker et modifier le logiciel **uniquement** pour proposer une Pull Request au dépôt officiel. Le contributeur accorde au titulaire une licence sur sa contribution.

Ce n'est pas une licence open source au sens de l'OSI.

## 12. Historique de la documentation

| Date | Version | Changement |
|---|---|---|
| 2026-12-15 | 0.0.0 | Création du fichier ; ajout de la licence et du `.gitignore` |
| 2026-12-15 | 0.0.0 | Licence remplacée par PolyForm Strict 1.0.0 ; ajout de `CONTRIBUTING.md` ; anglais défini comme langue de l'application, avec traduction française |
| 2026-12-15 | 0.0.0 | Socle de l'application : Wails v3, module Go et paquets, frontend React traduit, `AppService`, CSP, commandes Task, ADR-0001 et ADR-0002 |
