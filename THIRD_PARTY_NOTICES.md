# Licences tierces

NEXORA intègre les composants suivants, distribués sous leur propre licence. Liste générée à partir de `go-licenses report` et de `pnpm licenses list --prod` ; à mettre à jour à chaque ajout de dépendance.

Les outils de développement (lint, tests, build) ne sont pas distribués avec l'application et n'apparaissent pas ici.

Après la migration vers Rust ([ADR-0011](./docs/adr/0011-migration-rust-skia.md)), cette liste sera générée par `cargo xtask licenses` à partir des crates réellement intégrés.

## Backend (Go)

| Module | Licence |
|---|---|
| `github.com/danieljoos/wincred` | MIT |
| `github.com/dustin/go-humanize` | MIT |
| `github.com/go-ole/go-ole` | MIT |
| `github.com/godbus/dbus/v5` | BSD-2-Clause (Linux uniquement) |
| `github.com/google/uuid` | BSD-3-Clause |
| `github.com/mattn/go-isatty` | MIT |
| `github.com/mfridman/interpolate` | MIT |
| `github.com/ncruces/go-strftime` | MIT |
| `github.com/pressly/goose/v3` | MIT |
| `github.com/fsnotify/fsnotify` | BSD-3-Clause |
| `github.com/remyoudompheng/bigfft` | BSD-3-Clause |
| `github.com/wailsapp/wails/v3` | ISC |
| `github.com/zalando/go-keyring` | MIT |
| `go.uber.org/multierr` | MIT |
| `golang.org/x/sync` | BSD-3-Clause |
| `golang.org/x/sys` | BSD-3-Clause |
| `gopkg.in/natefinch/lumberjack.v2` | MIT |
| `modernc.org/libc` | BSD-3-Clause |
| `modernc.org/mathutil` | BSD-3-Clause |
| `modernc.org/memory` | BSD-3-Clause |
| `modernc.org/sqlite` | BSD-3-Clause |

## Interface (npm, dépendances de production)

| Paquet | Version | Licence |
|---|---|---|
| `@dnd-kit/accessibility` | 3.1.1 | MIT |
| `@dnd-kit/core` | 6.3.1 | MIT |
| `@dnd-kit/modifiers` | 9.0.0 | MIT |
| `@dnd-kit/sortable` | 10.0.0 | MIT |
| `@dnd-kit/utilities` | 3.2.2 | MIT |
| `@floating-ui/core` | 1.8.0 | MIT |
| `@floating-ui/dom` | 1.8.0 | MIT |
| `@floating-ui/react-dom` | 2.1.9 | MIT |
| `@floating-ui/utils` | 0.2.12 | MIT |
| `@fontsource-variable/inter` | 5.3.1 | OFL-1.1 |
| `@fontsource-variable/jetbrains-mono` | 5.3.1 | OFL-1.1 |
| `@formatjs/fast-memoize` | 3.1.8 | MIT |
| `@formatjs/icu-messageformat-parser` | 3.5.23 | MIT |
| `@formatjs/icu-skeleton-parser` | 2.1.13 | MIT |
| `@radix-ui/react-accessible-icon` | 1.2.3 | MIT |
| `@radix-ui/react-accordion` | 1.3.4 | MIT |
| `@radix-ui/react-alert-dialog` | 1.2.4 | MIT |
| `@radix-ui/react-arrow` | 1.1.20 | MIT |
| `@radix-ui/react-aspect-ratio` | 1.2.3 | MIT |
| `@radix-ui/react-avatar` | 1.3.4 | MIT |
| `@radix-ui/react-checkbox` | 1.4.4 | MIT |
| `@radix-ui/react-collapsible` | 1.2.4 | MIT |
| `@radix-ui/react-collection` | 1.2.3 | MIT |
| `@radix-ui/react-compose-refs` | 1.1.7 | MIT |
| `@radix-ui/react-context` | 1.3.2 | MIT |
| `@radix-ui/react-context-menu` | 2.4.4 | MIT |
| `@radix-ui/react-dialog` | 1.3.4 | MIT |
| `@radix-ui/react-direction` | 1.2.2 | MIT |
| `@radix-ui/react-dismissable-layer` | 1.2.4 | MIT |
| `@radix-ui/react-dropdown-menu` | 2.2.4 | MIT |
| `@radix-ui/react-focus-guards` | 1.2.2 | MIT |
| `@radix-ui/react-focus-scope` | 1.3.4 | MIT |
| `@radix-ui/react-form` | 0.3.3 | MIT |
| `@radix-ui/react-hover-card` | 1.2.4 | MIT |
| `@radix-ui/react-id` | 1.1.6 | MIT |
| `@radix-ui/react-label` | 2.1.20 | MIT |
| `@radix-ui/react-menu` | 2.2.4 | MIT |
| `@radix-ui/react-menubar` | 1.2.4 | MIT |
| `@radix-ui/react-navigation-menu` | 1.4.4 | MIT |
| `@radix-ui/react-one-time-password-field` | 0.2.4 | MIT |
| `@radix-ui/react-password-toggle-field` | 0.2.4 | MIT |
| `@radix-ui/react-popover` | 1.3.4 | MIT |
| `@radix-ui/react-popper` | 1.4.3 | MIT |
| `@radix-ui/react-portal` | 1.2.3 | MIT |
| `@radix-ui/react-presence` | 1.1.13 | MIT |
| `@radix-ui/react-primitive` | 2.2.3 | MIT |
| `@radix-ui/react-progress` | 1.2.4 | MIT |
| `@radix-ui/react-radio-group` | 1.5.4 | MIT |
| `@radix-ui/react-roving-focus` | 1.2.4 | MIT |
| `@radix-ui/react-scroll-area` | 1.4.3 | MIT |
| `@radix-ui/react-select` | 2.4.4 | MIT |
| `@radix-ui/react-separator` | 1.2.3 | MIT |
| `@radix-ui/react-slider` | 1.6.4 | MIT |
| `@radix-ui/react-slot` | 1.5.3 | MIT |
| `@radix-ui/react-switch` | 1.4.4 | MIT |
| `@radix-ui/react-tabs` | 1.2.4 | MIT |
| `@radix-ui/react-toast` | 1.3.4 | MIT |
| `@radix-ui/react-toggle` | 1.2.4 | MIT |
| `@radix-ui/react-toggle-group` | 1.2.4 | MIT |
| `@radix-ui/react-toolbar` | 1.2.4 | MIT |
| `@radix-ui/react-tooltip` | 1.4.4 | MIT |
| `@radix-ui/react-use-callback-ref` | 1.1.7 | MIT |
| `@radix-ui/react-use-controllable-state` | 1.3.3 | MIT |
| `@radix-ui/react-use-effect-event` | 0.0.7 | MIT |
| `@radix-ui/react-use-escape-keydown` | 1.1.8 | MIT |
| `@radix-ui/react-use-is-hydrated` | 0.1.5 | MIT |
| `@radix-ui/react-use-layout-effect` | 1.1.6 | MIT |
| `@radix-ui/react-use-previous` | 1.1.6 | MIT |
| `@radix-ui/react-use-size` | 1.1.7 | MIT |
| `@radix-ui/react-visually-hidden` | 1.2.16 | MIT |
| `@radix-ui/utils` | 0.0.5 | MIT |
| `@shikijs/core` | 4.6.1 | MIT |
| `@shikijs/engine-javascript` | 4.6.1 | MIT |
| `@shikijs/engine-oniguruma` | 4.6.1 | MIT |
| `@shikijs/langs` | 4.6.1 | MIT |
| `@shikijs/primitive` | 4.6.1 | MIT |
| `@shikijs/themes` | 4.6.1 | MIT |
| `@shikijs/types` | 4.6.1 | MIT |
| `@shikijs/vscode-textmate` | 10.1.0 | MIT |
| `@tanstack/history` | 1.162.5 | MIT |
| `@tanstack/query-core` | 5.108.7 | MIT |
| `@tanstack/react-query` | 5.108.7 | MIT |
| `@tanstack/react-router` | 1.171.0 | MIT |
| `@tanstack/react-store` | 0.11.4 | MIT |
| `@tanstack/react-virtual` | 3.14.32 | MIT |
| `@tanstack/router-core` | 1.172.0 | MIT |
| `@tanstack/store` | 0.11.3 | MIT |
| `@tanstack/virtual-core` | 3.19.17 | MIT |
| `@types/hast` | 3.0.5 | MIT |
| `@types/mdast` | 4.0.4 | MIT |
| `@types/react` | 19.3.3 | MIT |
| `@types/react-dom` | 19.3.0 | MIT |
| `@types/unist` | 3.0.3 | MIT |
| `@ungap/structured-clone` | 1.4.0 | ISC |
| `@wailsio/runtime` | 3.1.0 | MIT |
| `@xterm/addon-fit` | 0.11.0 | MIT |
| `@xterm/addon-search` | 0.16.0 | MIT |
| `@xterm/addon-serialize` | 0.14.0 | MIT |
| `@xterm/addon-unicode11` | 0.9.0 | MIT |
| `@xterm/addon-web-links` | 0.12.0 | MIT |
| `@xterm/addon-webgl` | 0.19.0 | MIT |
| `@xterm/xterm` | 6.0.0 | MIT |
| `ccount` | 2.0.1 | MIT |
| `character-entities-html4` | 2.1.0 | MIT |
| `character-entities-legacy` | 3.0.0 | MIT |
| `cmdk` | 1.1.1 | MIT |
| `comma-separated-tokens` | 2.0.3 | MIT |
| `cookie-es` | 3.1.1 | MIT |
| `csstype` | 3.2.4 | MIT |
| `dequal` | 2.0.3 | MIT |
| `detect-node-es` | 1.1.0 | MIT |
| `devlop` | 1.1.0 | MIT |
| `get-nonce` | 1.0.1 | MIT |
| `hast-util-to-html` | 9.0.7 | MIT |
| `hast-util-whitespace` | 3.0.0 | MIT |
| `html-parse-stringify` | 4.0.1 | MIT |
| `html-void-elements` | 3.0.0 | MIT |
| `i18next` | 27.2.11 | MIT |
| `i18next-icu` | 2.7.1 | MIT |
| `intl-messageformat` | 12.2.1 | BSD-3-Clause |
| `isbot` | 5.2.5 | Unlicense |
| `lucide-react` | 1.89.0 | ISC |
| `mdast-util-to-hast` | 13.2.2 | MIT |
| `micromark-util-character` | 2.1.1 | MIT |
| `micromark-util-encode` | 2.0.1 | MIT |
| `micromark-util-sanitize-uri` | 2.0.1 | MIT |
| `micromark-util-symbol` | 2.0.1 | MIT |
| `micromark-util-types` | 2.0.3 | MIT |
| `oniguruma-parser` | 0.12.2 | MIT |
| `oniguruma-to-es` | 4.3.6 | MIT |
| `property-information` | 7.2.0 | MIT |
| `radix-ui` | 1.8.4 | MIT |
| `react` | 19.3.1 | MIT |
| `react-dom` | 19.3.1 | MIT |
| `react-i18next` | 18.0.3 | MIT |
| `react-remove-scroll` | 2.7.2 | MIT |
| `react-remove-scroll-bar` | 2.3.8 | MIT |
| `react-resizable-panels` | 4.27.2 | MIT |
| `react-style-singleton` | 2.2.3 | MIT |
| `regex` | 6.1.0 | MIT |
| `regex-recursion` | 6.0.2 | MIT |
| `regex-utilities` | 2.3.0 | MIT |
| `scheduler` | 0.28.0 | MIT |
| `seroval` | 1.9.0 | MIT |
| `seroval-plugins` | 1.9.0 | MIT |
| `shiki` | 4.6.1 | MIT |
| `space-separated-tokens` | 2.0.2 | MIT |
| `stringify-entities` | 4.0.5 | MIT |
| `trim-lines` | 3.0.1 | MIT |
| `tslib` | 2.9.1 | 0BSD |
| `typescript` | 6.0.3 | Apache-2.0 |
| `unist-util-is` | 6.0.1 | MIT |
| `unist-util-position` | 5.0.0 | MIT |
| `unist-util-stringify-position` | 4.0.0 | MIT |
| `unist-util-visit` | 5.2.0 | MIT |
| `unist-util-visit-parents` | 6.1.0 | MIT |
| `use-callback-ref` | 1.3.3 | MIT |
| `use-sidecar` | 1.1.3 | MIT |
| `use-sync-external-store` | 1.7.0 | MIT |
| `vfile` | 6.0.3 | MIT |
| `vfile-message` | 4.0.4 | MIT |
| `zod` | 4.6.7 | MIT |
| `zustand` | 5.1.0 | MIT |
| `zwitch` | 2.0.4 | MIT |

## Logos de technologies

Les logos des langages et technologies (`frontend/src/shared/ui/tech-logos.ts`) sont des tracés SVG repris de [Simple Icons](https://simpleicons.org) 16.41.0, sous **CC0 1.0** (domaine public), et embarqués dans l'application (aucun chargement réseau). Seules les icônes sans licence propre (couvertes par la licence CC0 du projet) ou explicitement sous CC0 sont reprises : Node.js, TypeScript, pnpm, npm, Bun, Go, Python, uv, Poetry, Gradle, Kotlin, .NET, F#, Dart, Swift, Elixir, CMake, Docker, Terraform, Wails, GitHub. Les icônes publiées sous une autre licence (CC-BY, CC-BY-SA, CC-BY-NC-ND, MIT, BSD) ne sont pas reprises : Yarn, Rust, PHP, Ruby, GNU Make, Tauri, Deno, OpenJDK utilisent une icône générique de Lucide.

Ces logos restent des marques de leurs propriétaires ; ils servent uniquement à identifier la technologie d'un projet.

## Polices embarquées

Les polices de l'interface sont embarquées dans l'application (aucun chargement réseau) :

| Police | Paquet | Licence |
|---|---|---|
| Inter | `@fontsource-variable/inter` | SIL Open Font License 1.1 |
| JetBrains Mono | `@fontsource-variable/jetbrains-mono` | SIL Open Font License 1.1 |

La SIL Open Font License autorise l'intégration et la redistribution des polices avec un logiciel, à condition de ne pas les vendre seules et de conserver leur licence (incluse dans les paquets).

`isbot` (dépendance de TanStack Router) est sous Unlicense (domaine public).

## Crates Rust (migration en cours)

Crates tiers intégrés à `nexora.exe` (version Rust), générés par `cargo xtask licenses` et vérifiés en CI.

<!-- rust-crates:begin -->
| Crate | Version | Licence | Source |
|---|---|---|---|
| `aho-corasick` | 1.1.5 | Unlicense OR MIT | https://github.com/BurntSushi/aho-corasick |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | https://github.com/rust-lang/cfg-if |
| `crossbeam-channel` | 0.5.17 | MIT OR Apache-2.0 | https://github.com/crossbeam-rs/crossbeam |
| `crossbeam-utils` | 0.8.23 | MIT OR Apache-2.0 | https://github.com/crossbeam-rs/crossbeam |
| `deranged` | 0.5.9 | MIT OR Apache-2.0 | https://github.com/jhpratt/deranged |
| `equivalent` | 1.0.3 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/equivalent |
| `foldhash` | 0.2.0 | Zlib | https://github.com/orlp/foldhash |
| `getrandom` | 0.4.4 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| `hashbrown` | 0.17.2 | MIT OR Apache-2.0 | https://github.com/rust-lang/hashbrown |
| `indexmap` | 2.15.0 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/indexmap |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa |
| `lazy_static` | 1.5.1 | MIT OR Apache-2.0 | https://github.com/rust-lang-nursery/lazy-static.rs |
| `log` | 0.4.35 | MIT OR Apache-2.0 | https://github.com/rust-lang/log |
| `memchr` | 2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr |
| `nu-ansi-term` | 0.50.3 | MIT | https://github.com/nushell/nu-ansi-term |
| `num-conv` | 0.2.2 | MIT OR Apache-2.0 | https://github.com/jhpratt/num-conv |
| `pin-project-lite` | 0.2.19 | Apache-2.0 OR MIT | https://github.com/taiki-e/pin-project-lite |
| `powerfmt` | 0.2.1 | MIT OR Apache-2.0 | https://github.com/jhpratt/powerfmt |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | https://github.com/dtolnay/quote |
| `rand_core` | 0.10.1 | MIT OR Apache-2.0 | https://github.com/rust-random/rand_core |
| `regex` | 1.13.2 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex |
| `regex-automata` | 0.4.19 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex |
| `regex-syntax` | 0.8.12 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| `sha1_smol` | 1.0.1 | BSD-3-Clause | https://github.com/mitsuhiko/sha1-smol |
| `sharded-slab` | 0.1.7 | MIT | https://github.com/hawkw/sharded-slab |
| `symlink` | 0.1.0 | MIT/Apache-2.0 | https://gitlab.com/chris-morgan/symlink |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| `thiserror` | 2.0.21 | MIT OR Apache-2.0 | https://github.com/dtolnay/thiserror |
| `thiserror-impl` | 2.0.21 | MIT OR Apache-2.0 | https://github.com/dtolnay/thiserror |
| `thread_local` | 1.1.10 | MIT OR Apache-2.0 | https://github.com/Amanieu/thread_local-rs |
| `time` | 0.3.55 | MIT OR Apache-2.0 | https://github.com/time-rs/time |
| `time-core` | 0.1.9 | MIT OR Apache-2.0 | https://github.com/time-rs/time |
| `time-macros` | 0.2.32 | MIT OR Apache-2.0 | https://github.com/time-rs/time |
| `tracing` | 0.1.45 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-appender` | 0.2.6 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-attributes` | 0.1.32 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-core` | 0.1.37 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-serde` | 0.2.1 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-subscriber` | 0.3.24 | MIT | https://github.com/tokio-rs/tracing |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident |
| `uuid` | 1.29.3 | Apache-2.0 OR MIT | https://github.com/uuid-rs/uuid |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-collections` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-core` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-future` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-implement` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-interface` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.2.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-numerics` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-reference` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-result` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-strings` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-threading` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-time` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `zmij` | 1.0.23 | MIT | https://github.com/dtolnay/zmij |
<!-- rust-crates:end -->
