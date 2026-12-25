# Guide de développement

NEXORA est écrit en Rust, avec une interface GPUI ([ADR-0011](./adr/0011-migration-rust-skia.md), [ADR-0012](./adr/0012-interface-gpui.md)). L'environnement se réduit à Rust, aux Build Tools de Visual Studio et à Git.

## 1. Installation

Prérequis : Windows 10 (1809+) ou 11, [Rustup](https://rustup.rs), les Build Tools de Visual Studio avec la charge de travail C++, Git 2.40 ou plus. NSIS 3 est facultatif (installateur).

```powershell
winget install Rustlang.Rustup      # la version de Rust est lue dans rust-toolchain.toml
git clone https://github.com/AbdelRMB/NEXORA.git
cd NEXORA
cargo xtask doctor                  # vérifie Rust, MSVC, Git, cargo-deny, NSIS
copy .env.example .env              # facultatif : variables de développement
cargo xtask dev                     # nexora-dev.exe, séparé de NEXORA installé
```

## 2. Commandes

| Commande | Effet |
|---|---|
| `cargo xtask doctor` | Vérifie Rust (version figée), Git, les Build Tools C++ ; signale `cargo-deny` et NSIS |
| `cargo xtask dev` | Compile et lance `nexora-dev.exe`, une application séparée de NEXORA installé (voir ci-dessous) |
| `cargo xtask build` · `run` | Build release `target/release/nexora.exe` · le lance |
| `cargo xtask package` | Installateur NSIS (`--user` : sans droits d'administrateur), nécessite NSIS 3 |
| `cargo xtask keygen` · `release` · `publish` | Clé de signature des mises à jour · installateurs et manifeste signé à publier · publication sur le serveur des mises à jour ([UPDATES.md](./UPDATES.md)) |
| `cargo xtask version` · `changelog` | Fixe la version (SemVer, préversions `-alpha.N`, `-beta.N`, `-rc.N`) et date le changelog · brouillon du changelog depuis les commits ([ADR-0014](./adr/0014-versions-et-changelog.md)) |
| `cargo xtask lint` | `rustfmt`, `clippy`, couches, traductions, licences, `cargo deny` |
| `cargo xtask test` | Tous les tests |
| `cargo xtask e2e` | Tests de bout en bout sur la vraie application, dans chaque langue ; ouvre des fenêtres en arrière-plan, sans prendre la souris, le clavier ni le focus (`--lang en`, `fr` ou `en-XA` : une seule langue ; un mot : les scénarios dont le nom le contient) |
| `cargo xtask visual` | Compare les écrans principaux, dans les deux thèmes, aux images acceptées avant (`--accept`) ; voir [TESTING.md](./TESTING.md) |
| `cargo xtask check-layers` | Dépendances entre crates, `unsafe` confiné |
| `cargo xtask i18n-check` · `i18n-extract` | Catalogues complets · ajoute les clés utilisées et absentes, à traduire |
| `cargo xtask licenses` | Régénère la liste des crates de `THIRD_PARTY_NOTICES.md` |
| `cargo xtask gallery` | Galerie des composants |

Un build de développement est une autre application que NEXORA installé : fenêtre « NEXORA Dev », processus `nexora-dev.exe` (lancé par `cargo xtask dev`), verrou d'instance `com.nexora.app.dev`, secrets rangés sous le service `NEXORA-dev` du coffre de Windows, et données dans `NEXORA_DATA_DIR` ou, à défaut, `%LOCALAPPDATA%\NEXORA-dev`. Les deux peuvent tourner en même temps sans se voir.

Variables de développement : `NEXORA_DATA_DIR` (dossier de données séparé, pour ne pas toucher aux vraies données), `NEXORA_LOG_LEVEL`, `NEXORA_GITHUB_CLIENT_ID` (connexion par navigateur), `NEXORA_TERMINAL_METRICS` ; voir la section 5 de [Documentation.md](../Documentation.md).

## 3. Structure

Voir [ARCHITECTURE.md](./ARCHITECTURE.md) et la section 2 de [Documentation.md](../Documentation.md). Tests : [TESTING.md](./TESTING.md). Mesures de performance : [PERFORMANCE.md](./PERFORMANCE.md).

## 4. Ajouter…

- **Une migration** : nouveau fichier `crates/nexora-db/migrations/000NN_<nom>.sql` (sections `-- +migrate Up` et `-- +migrate Down`), ajouté à la liste `MIGRATIONS` de `migrate.rs` ; ne jamais modifier une migration publiée.
- **Une requête** : une fonction dans `crates/nexora-db/src/queries/`, ajoutée à `queries::all()` (préparée par le test `every_query_prepares_on_a_migrated_database`).
- **Un texte d'interface** : une clé dans `crates/nexora-i18n/locales/en/*.ftl` **et** `fr/*.ftl`, utilisée avec `msg!` ; `cargo xtask i18n-check` doit passer.
- **Une dépendance entre crates** : la déclarer dans la matrice de `xtask check-layers`.
- **Une dépendance externe** : vérifier sa licence avec `cargo deny check licenses`, puis `cargo xtask licenses`.

## 5. Dépannage Windows

- **`link.exe` ou `rc.exe` introuvable** : installer les Build Tools de Visual Studio avec la charge de travail C++ (`cargo xtask doctor`).
- **Build lent ou fichiers bloqués** : exclure le dossier du dépôt et `target/` de l'analyse en temps réel de l'antivirus.
- **`nexora.exe` verrouillé pendant un build** : fermer l'application (instance unique) avant `cargo build`.
- **Chemins trop longs** : activer `git config --global core.longpaths true`.
