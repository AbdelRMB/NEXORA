# ADR-0011 : Migration vers Rust et un rendu natif Skia, sans WebView

- **Statut** : Accepté pour la migration vers Rust ; **interface remplacée par [ADR-0012](./0012-interface-gpui.md)** (GPUI à la place de Skia, `winit`, `taffy`, AccessKit direct et du framework `nexora-ui` complet)
- **Date** : 2026-12-16
- **Tâche** : MIG-001

## Contexte

NEXORA est aujourd'hui écrit en Go (backend) et en React dans une WebView2 (Wails v3, [ADR-0002](./0002-wails-v3.md)). Le propriétaire du projet veut :

- **aucune WebView** : pas de moteur de navigateur embarqué, ni Chromium ni WebView2 ;
- une **liberté visuelle totale** : effets, animations, composants entièrement maîtrisés, sans plafond imposé par un framework ;
- une **consommation mémoire minimale** : la WebView représente à elle seule l'essentiel de la mémoire de l'application (l'objectif actuel, 250 Mo au repos, la compte) ;
- un seul langage pour toute l'application : **Rust**.

Contraintes à garder : Windows 10 (1809+) et 11 en V1, portabilité future vers Linux et macOS, accessibilité (lecteur d'écran, clavier), traduction complète anglais et français, règles de sécurité existantes ([SECURITY.md](../SECURITY.md)), licences compatibles avec la PolyForm Strict ([LICENSE](../../LICENSE)), données des utilisateurs conservées (base SQLite, coffre de secrets).

## Options envisagées

1. **Go + Flutter Desktop** : rendu très soigné et accessible, mais deux langages (Go et Dart) et un pont FFI à maintenir.
2. **Goose** (langage de W. van Oortmerssen) : rendu GPU rapide, mais langage expérimental, interface Nuklear sans accessibilité, ni processus, ni réseau, ni SQLite dans sa bibliothèque.
3. **Rust + framework complet** (GPUI, iced, egui) : productif, mais la liberté visuelle est bornée par les éléments que le framework sait dessiner ; GPUI n'est pas en version stable, egui a un rendu moins raffiné.
4. **Rust + Skia + composants maison** : liberté totale (Skia est le moteur de Chrome, d'Android et de Flutter), rendu GPU, mémoire maîtrisée, accessibilité par AccessKit ; en contrepartie, la bibliothèque de composants est à écrire.
5. **Rust + wgpu + vello** : liberté totale aussi, mais vello est encore jeune et le rendu du texte reste à assembler.

## Décision

NEXORA est **réécrit entièrement en Rust**, avec une **interface native dessinée par Skia** et un **framework d'interface maison** (`nexora-ui`), sans WebView.

### Stack retenue

| Couche | Choix | Licence |
|---|---|---|
| Langage | Rust stable, édition 2024, version figée dans `rust-toolchain.toml` | MIT / Apache-2.0 |
| Fenêtres, clavier, souris, saisie (IME) | `winit` | Apache-2.0 |
| Rendu 2D | **Skia** via `skia-safe`, backend Direct3D 12, repli en rendu CPU | MIT (Skia : BSD-3) |
| Texte | Paragraphes de Skia (`textlayout`, mise en forme HarfBuzz) | MIT · BSD-3 · données ICU (Unicode-3.0, approuvée) |
| Mise en page | `taffy` (flexbox, grille) | MIT |
| Accessibilité | `accesskit` + `accesskit_winit` (UI Automation sous Windows) | MIT / Apache-2.0 |
| Framework d'interface | `nexora-ui`, écrit dans le projet : arbre d'éléments retenu, signaux réactifs fins, rendu à la demande | — |
| API Windows | `windows` (ConPTY, Job Objects, Credential Manager, DWM, Shell, volumes, Toolhelp32) | MIT / Apache-2.0 |
| Concurrence | Threads de la bibliothèque standard, pool borné, `crossbeam-channel` ; **aucun runtime async** | MIT / Apache-2.0 |
| Base de données | SQLite via `rusqlite` (SQLite intégré, FTS5) | MIT (SQLite : domaine public) |
| Migrations | Exécuteur écrit dans le projet, **compatible goose** : mêmes fichiers SQL (`-- +goose Up`), même table `goose_db_version` | — |
| Sérialisation | `serde`, `serde_json` | MIT / Apache-2.0 |
| Erreurs | `thiserror`, codes stables identiques à l'existant | MIT / Apache-2.0 |
| Logs | `tracing`, `tracing-subscriber`, `tracing-appender`, couche de masquage des secrets | MIT |
| HTTP | `ureq` + `native-tls` (SChannel de Windows, certificats du système) | MIT / Apache-2.0 |
| Git | Git en ligne de commande, inchangé ([ADR-0007](./0007-git-cli-uniquement.md)) | — |
| Émulateur de terminal | `alacritty_terminal` (grille VT), dessiné par `nexora-ui` | Apache-2.0 |
| Recherche floue | `nucleo-matcher` | MPL-2.0 |
| Coloration syntaxique | `syntect` (moteur `fancy-regex`, syntaxes chargées à la demande) | MIT |
| Markdown | `pulldown-cmark` | MIT |
| Diff intra-ligne | `imara-diff` | Apache-2.0 |
| Traductions | `fluent-bundle` ; les textes passent par un type `Msg` : un texte en dur ne compile pas | MIT / Apache-2.0 |
| Images et icônes | Décodage et SVG de Skia ; icônes Lucide | ISC |
| Surveillance de fichiers | `notify` | CC0-1.0 (acceptée ; la licence exacte de la version retenue est vérifiée par `cargo-deny`) |
| Tests | `cargo test`, `insta` (captures), `proptest`, `cargo-fuzz`, rendu sans écran | Apache-2.0 · MIT / Apache-2.0 |
| Qualité | `rustfmt`, `clippy` (pedantic), `cargo-deny` (licences, failles, doublons), `cargo-machete` | — |
| Build | `cargo xtask` (aucun Node, pnpm ni Task), installateur NSIS | — |

Plus tard, selon la roadmap : `rrule` (récurrence, MIT / Apache-2.0), `wasmi` (extensions WASM, MIT / Apache-2.0), `ed25519-dalek` (signature des mises à jour, BSD-3).

### Principes de sobriété

- **Rendu à la demande** : aucune image n'est dessinée quand rien ne change ; une animation ne demande des images que pendant sa durée. Au repos, l'application consomme 0 % de processeur.
- **Couches mises en cache** : chaque sous-arbre stable est enregistré une fois (`SkPicture`) et rejoué ; seules les zones modifiées sont redessinées.
- **Caches bornés** : glyphes, images, coloration, réponses GitHub ; tailles maximales fixées et mesurées.
- **Listes virtualisées** partout : seules les lignes visibles existent.
- **Pas de runtime async** : des threads bornés et des canaux ; l'interface ne se bloque jamais.
- **Chaînes partagées** (`Arc<str>`) plutôt que copiées entre le backend et l'interface.

Objectifs, mesurés en fin de migration : mémoire au repos (5 projets ouverts, 3 terminaux) **inférieure à 80 Mo**, première image **en moins de 400 ms**, latence de frappe du terminal **inférieure à 8 ms**, défilement de 10 000 projets **à 120 images par seconde**.

## Conséquences

- **`unsafe`** : refusé dans tout l'espace de travail (`unsafe_code = "deny"`) ; seul `nexora-platform` le lève, à la racine du crate, ce que vérifie `cargo xtask check-layers`.
- **Plus simple** : un seul langage et une seule chaîne de build ; plus de pont IPC, de bindings générés ni de surface Wails à protéger (les « méthodes liées » deviennent des appels de fonctions internes) ; plus de WebView à fournir à l'installation ; contrôle total du rendu.
- **Plus difficile** : la bibliothèque de composants (champs de texte, menus, dialogues, listes, focus, accessibilité) est à écrire et à tester ; c'est le premier chantier de la migration.
- **Données conservées** : la base `nexora.db`, ses migrations et les entrées du coffre (`NEXORA:*`) sont reprises telles quelles ; un utilisateur de la version Go garde ses projets, ses paramètres et sa connexion GitHub.
- **Licences** : Unicode-3.0 (données ICU de Skia) approuvée par le propriétaire le 2026-12-16 et ajoutée à la liste acceptée ; CC0-1.0 en faisait déjà partie. Toute dépendance que `cargo-deny` signalerait hors de la liste reste à approuver avant l'ajout.
- **Chaîne d'approvisionnement** : `skia-safe` télécharge des binaires Skia précompilés pendant le build ; la version est figée, l'empreinte des binaires vérifiée, et la compilation de Skia depuis les sources reste possible (plus lente).
- **ADR remplacés** : [ADR-0002](./0002-wails-v3.md) (Wails), [ADR-0003](./0003-paquets-et-couches.md) (paquets Go, remplacés par des crates), [ADR-0004](./0004-sqlite-goose-sqlc.md) pour sqlc et le pilote (le format goose est gardé), [ADR-0010](./0010-pty-et-transport-du-terminal.md) pour le transport (ConPTY direct est gardé). Les ADR 0005 à 0009 restent valables et sont portés tels quels.
- **À revoir** si le prototype de la phase R01 échoue sur l'un de ses critères (mémoire, latence, saisie, accessibilité) : la décision serait alors réexaminée, avec GPUI ou egui comme alternatives.
- Le plan détaillé (phases R00 à R13) a été suivi jusqu'à la fin de la migration, le 2026-12-18, puis retiré du dépôt.
