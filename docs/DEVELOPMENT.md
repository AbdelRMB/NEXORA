# Guide de développement

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md), interface avec GPUI : [ADR-0012](./adr/0012-interface-gpui.md)) : ce document décrit la version actuelle (Go, Wails, React). Pendant la migration, le code Rust vit dans `crates/` à côté du code Go, qui reste la version distribuée. La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

## 1. Installation

Prérequis : Windows 10 (1809+) ou 11, [Go](https://go.dev/dl/) 1.26 ou plus, [Node.js](https://nodejs.org/) 24 ou plus, [pnpm](https://pnpm.io/) 10, Git. WebView2 est fourni avec Windows 11.

```powershell
winget install GoLang.Go
go install github.com/go-task/task/v3/cmd/task@latest
git clone https://github.com/AbdelRMB/NEXORA.git
cd NEXORA
task tools      # wails3, sqlc et golangci-lint aux versions épinglées
task doctor     # vérifie l'environnement, dont WebView2
copy .env.example .env
task dev
```

`task tools` installe `wails3` dans `%USERPROFILE%\go\bin` (à ajouter au `PATH`) et les autres outils dans `.tools/bin` (ignoré par Git).

## 2. Commandes

| Commande | Effet |
|---|---|
| `task dev` | Application avec rechargement à chaud ; lit `.env` |
| `task dev:web` | Interface seule dans un navigateur (<http://127.0.0.1:9245>), backend simulé par `frontend/src/mocks/bindings.ts` |
| `task build` | `bin/nexora.exe`, avec version et commit injectés |
| `task run` | Lance le binaire construit |
| `task package` | Installateur NSIS (nécessite `makensis`) |
| `task generate` | Bindings TypeScript, code sqlc, rapport de surface IPC |
| `task lint` | golangci-lint, règles de couches, ESLint, Prettier, TypeScript |
| `task test` | Tests Go et frontend ; `task test:go -- -race` si un compilateur C est installé |
| `task licenses` | Licences des dépendances Go |
| `task i18n:extract` | Ajoute les clés de traduction utilisées et absentes, à traduire |
| `pnpm --dir frontend screenshots:pseudo` | Captures en pseudo-langue (`task dev:web` lancé) |

## 3. Structure

Voir [ARCHITECTURE.md](./ARCHITECTURE.md) et la section 2 de [Documentation.md](../Documentation.md). Tests : [TESTING.md](./TESTING.md). Mesures de performance : [PERFORMANCE.md](./PERFORMANCE.md).

Variable des builds de développement (tag `dev`) : `NEXORA_REMOTE_DEBUGGING_PORT` ouvre le port de débogage de WebView2, pour piloter l'interface depuis un script ([TERMINAL.md](./TERMINAL.md#mesurer)).

## 4. Ajouter…

- **Un service lié** : créer le type dans `internal/app`, l'ajouter à `BoundServiceTypes()` et à `cmd/nexora/main.go`, puis `task generate`. Exposer ses méthodes au frontend dans `frontend/src/shared/lib/ipc.ts` et dans les mocks.
- **Une migration** : nouveau fichier `internal/db/migrations/000NN_<nom>.sql` avec `-- +goose Up` et `-- +goose Down`. Ne jamais modifier une migration publiée.
- **Une requête** : l'écrire dans `internal/db/queries/*.sql` avec une annotation `-- name: … :one|:many|:exec`, puis `task generate`.
- **Un texte d'interface** : une clé dans `frontend/src/locales/en/*.json` **et** `fr/*.json`, utilisée avec `t("…")`.
- **Une dépendance entre paquets Go** : la déclarer dans le `doc.go` du paquet qui importe (ligne `Allowed internal dependencies`).

## 5. Dépannage Windows

- **`wails3` introuvable** : ajouter `%USERPROFILE%\go\bin` au `PATH` puis rouvrir le terminal.
- **Build lent ou fichiers bloqués** : exclure le dossier du dépôt et `%LOCALAPPDATA%\go-build` de l'analyse en temps réel de l'antivirus.
- **Chemins trop longs** : activer `git config --global core.longpaths true` ; l'application elle-même déclare `longPathAware`.
- **Écran blanc** : vérifier WebView2 avec `task doctor`.
- **`pnpm` refuse une version** : elle a moins de 7 jours (`minimum-release-age`) ; attendre ou choisir la version précédente.
- **`go test -race` échoue** : le détecteur de courses exige CGO et un compilateur C (MinGW-w64) ; la CI l'exécute.

## Migration vers Rust

Après la bascule, l'environnement de développement se réduit à Rust, aux Build Tools de Visual Studio et à Git : plus de Go, Node.js, pnpm, Task ni WebView2.

```powershell
winget install Rustlang.Rustup      # la version est lue dans rust-toolchain.toml
cargo xtask doctor                  # vérifie Rust, MSVC, Git, NSIS
cargo xtask dev                     # application en mode développement
```

Disponibles dès maintenant (phase R00) :

| Commande | Effet | Remplace |
|---|---|---|
| `cargo xtask doctor` | Vérifie Rust, Git, les Build Tools C++, `cargo-deny`, NSIS | `task doctor` |
| `cargo xtask lint` | `rustfmt`, `clippy`, couches, licences, `cargo deny` | `task lint` |
| `cargo xtask test` | Tous les tests Rust | `task test` |
| `cargo xtask check-layers` | Dépendances entre crates, `unsafe` confiné | `go run ./scripts/checklayers` |
| `cargo xtask licenses` | Régénère la partie Rust de `THIRD_PARTY_NOTICES.md` | `task licenses` |
| `cargo xtask build` · `run` · `dev` | Build release, lancement, version de développement | `task build` · `task run` · `task dev` |

À venir : `cargo xtask gallery` (galerie des composants, MIG-066), `i18n-check` et `i18n-extract` (MIG-072), `package` (installateur NSIS, MIG-140).

**Ajouter…**

- **Une migration** : nouveau fichier `crates/nexora-db/migrations/000NN_<nom>.sql` au format goose ; ne jamais modifier une migration publiée.
- **Une requête** : une fonction dans `crates/nexora-db/src/queries/`, couverte par le test de préparation des requêtes.
- **Un texte d'interface** : une clé dans `crates/nexora-i18n/locales/en/*.ftl` **et** `fr/*.ftl`, passée aux composants sous forme de `Msg`.
- **Une dépendance entre crates** : la déclarer dans la matrice de `xtask check-layers`.
- **Une dépendance externe** : vérifier sa licence avec `cargo deny check licenses`, puis `cargo xtask licenses`.
