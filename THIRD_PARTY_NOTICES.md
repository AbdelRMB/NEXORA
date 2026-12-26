# Licences tierces

NEXORA intègre les composants suivants, distribués sous leur propre licence. La liste des crates est générée par `cargo xtask licenses` à partir des crates réellement intégrés à `nexora.exe` et vérifiée en CI (`cargo xtask licenses --check`, `cargo deny check`).

Les outils de développement (lint, tests, build) ne sont pas distribués avec l'application et n'apparaissent pas ici.

## Logos de technologies

Les logos des langages et technologies (`crates/nexora-widgets/assets/tech`) sont des tracés SVG repris de [Simple Icons](https://simpleicons.org) 16.41.0, sous **CC0 1.0** (domaine public), et embarqués dans l'application (aucun chargement réseau). Seules les icônes sans licence propre (couvertes par la licence CC0 du projet) ou explicitement sous CC0 sont reprises : Node.js, TypeScript, pnpm, npm, Bun, Go, Python, uv, Poetry, Gradle, Kotlin, .NET, F#, Dart, Swift, Elixir, CMake, Docker, Terraform, Wails, GitHub. Les icônes publiées sous une autre licence (CC-BY, CC-BY-SA, CC-BY-NC-ND, MIT, BSD) ne sont pas reprises : Yarn, Rust, PHP, Ruby, GNU Make, Tauri, Deno, OpenJDK utilisent une icône générique de Lucide.

Ces logos restent des marques de leurs propriétaires ; ils servent uniquement à identifier la technologie d'un projet.

## Icônes de l'interface

L'application embarque 124 icônes de [Lucide](https://lucide.dev) 1.89.0, copiées en SVG dans `crates/nexora-widgets/assets/icons`. Lucide est sous licence **ISC** ; sa licence est conservée à côté des fichiers (`crates/nexora-widgets/assets/icons/LICENSE`).

## Grammaires de coloration syntaxique

La coloration du code utilise d'abord les grammaires [tree-sitter](https://tree-sitter.github.io) embarquées (crates `tree-sitter-*`, licence MIT, avec leurs requêtes `highlights.scm`) pour Rust, JavaScript, TypeScript, JSON, Python, Go, C, C++, C#, Java, HTML, CSS, Markdown, YAML, TOML, SQL, Bash et PowerShell ; pour les autres langages, les grammaires embarquées par le crate `syntect` (licence MIT), compilées à partir des définitions de langages de Sublime Text ([sublimehq/Packages](https://github.com/sublimehq/Packages)). Aucun thème de couleurs tiers n'est embarqué : les couleurs viennent du thème de NEXORA.

## Polices embarquées

Les polices de l'interface sont embarquées dans l'application (aucun chargement réseau) :

| Police | Licence |
|---|---|
| Inter | SIL Open Font License 1.1 |
| JetBrains Mono | SIL Open Font License 1.1 |

Elles sont embarquées en TrueType, prises dans les publications officielles des auteurs ([Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1) : Regular, Medium, SemiBold, Bold ; [JetBrains Mono 2.304](https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304) : Regular, Bold), sous SIL Open Font License 1.1 ; leur licence est conservée à côté des fichiers (`crates/nexora-ui/assets/fonts/*-OFL.txt`).

La SIL Open Font License autorise l'intégration et la redistribution des polices avec un logiciel, à condition de ne pas les vendre seules et de conserver leur licence.

## Crates Rust

Crates tiers intégrés à `nexora.exe`, générés par `cargo xtask licenses` et vérifiés en CI.

<!-- rust-crates:begin -->
| Crate | Version | Licence | Source |
|---|---|---|---|
| `accesskit` | 0.24.1 | MIT OR Apache-2.0 | https://github.com/AccessKit/accesskit |
| `accesskit_consumer` | 0.38.0 | MIT OR Apache-2.0 | https://github.com/AccessKit/accesskit |
| `accesskit_windows` | 0.34.0 | MIT OR Apache-2.0 | https://github.com/AccessKit/accesskit |
| `adler2` | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | https://github.com/oyvindln/adler2 |
| `aead` | 0.6.1 | MIT OR Apache-2.0 | https://github.com/RustCrypto/traits |
| `aho-corasick` | 1.1.5 | Unlicense OR MIT | https://github.com/BurntSushi/aho-corasick |
| `alacritty_terminal` | 0.26.0 | Apache-2.0 | https://github.com/alacritty/alacritty |
| `aligned` | 0.4.3 | MIT OR Apache-2.0 | https://github.com/rust-embedded-community/aligned |
| `aligned-vec` | 0.6.4 | MIT | https://github.com/sarah-ek/aligned-vec/ |
| `alloca` | 0.4.0 | MIT | https://github.com/playXE/alloca-rs |
| `allocator-api2` | 0.2.22 | MIT OR Apache-2.0 | https://github.com/zakarumych/allocator-api2 |
| `anes` | 0.1.6 | MIT OR Apache-2.0 | https://github.com/zrzka/anes-rs |
| `anstyle` | 1.0.15 | MIT OR Apache-2.0 | https://github.com/rust-cli/anstyle.git |
| `anyhow` | 1.0.105 | MIT OR Apache-2.0 | https://github.com/dtolnay/anyhow |
| `arc-swap` | 1.9.5 | MIT OR Apache-2.0 | https://github.com/vorner/arc-swap |
| `arg_enum_proc_macro` | 0.3.4 | MIT | https://github.com/lu-zero/arg_enum_proc_macro |
| `arraydeque` | 0.5.1 | MIT/Apache-2.0 | https://github.com/andylokandy/arraydeque |
| `arrayref` | 0.3.9 | BSD-2-Clause | https://github.com/droundy/arrayref |
| `arrayvec` | 0.7.9 | MIT OR Apache-2.0 | https://github.com/bluss/arrayvec |
| `as-slice` | 0.2.1 | MIT OR Apache-2.0 | https://github.com/japaric/as-slice |
| `async-channel` | 2.5.0 | Apache-2.0 OR MIT | https://github.com/smol-rs/async-channel |
| `async-task` | 4.8.0 | Apache-2.0 OR MIT | https://github.com/smol-rs/async-task |
| `async-trait` | 0.1.92 | MIT OR Apache-2.0 | https://github.com/dtolnay/async-trait |
| `atomic` | 0.5.3 | Apache-2.0/MIT | https://github.com/Amanieu/atomic-rs |
| `atomic-waker` | 1.1.2 | Apache-2.0 OR MIT | https://github.com/smol-rs/atomic-waker |
| `av-scenechange` | 0.14.1 | MIT | https://github.com/rust-av/av-scenechange |
| `av1-grain` | 0.2.5 | BSD-2-Clause | https://github.com/rust-av/av1-grain |
| `avif-serialize` | 0.8.9 | BSD-3-Clause | https://github.com/kornelski/avif-serialize |
| `backtrace` | 0.3.77 | MIT OR Apache-2.0 | https://github.com/rust-lang/backtrace-rs |
| `base64` | 0.22.1 | MIT OR Apache-2.0 | https://github.com/marshallpierce/rust-base64 |
| `base64` | 0.23.1 | MIT OR Apache-2.0 | https://github.com/marshallpierce/rust-base64 |
| `base64ct` | 1.8.3 | Apache-2.0 OR MIT | https://github.com/RustCrypto/formats |
| `bincode` | 1.3.3 | MIT | https://github.com/servo/bincode |
| `bit-set` | 0.11.1 | Apache-2.0 OR MIT | https://github.com/contain-rs/bit-vec |
| `bit-set` | 0.8.0 | Apache-2.0 OR MIT | https://github.com/contain-rs/bit-set |
| `bit-vec` | 0.10.2 | Apache-2.0 OR MIT | https://github.com/contain-rs/bit-vec |
| `bit-vec` | 0.8.0 | Apache-2.0 OR MIT | https://github.com/contain-rs/bit-vec |
| `bit_field` | 0.10.4 | MIT OR Apache-2.0 | https://github.com/phil-opp/rust-bit-field |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | https://github.com/bitflags/bitflags |
| `bitstream-io` | 4.10.0 | MIT/Apache-2.0 | https://github.com/tuffy/bitstream-io |
| `block-buffer` | 0.10.4 | MIT OR Apache-2.0 | https://github.com/RustCrypto/utils |
| `block-buffer` | 0.12.2 | MIT OR Apache-2.0 | https://github.com/RustCrypto/utils |
| `block-padding` | 0.4.2 | MIT OR Apache-2.0 | https://github.com/RustCrypto/utils |
| `borsh` | 1.9.0 | MIT OR Apache-2.0 | https://github.com/near/borsh-rs |
| `borsh-derive` | 1.9.0 | Apache-2.0 | https://github.com/near/borsh-rs |
| `btoi` | 0.5.0 | MIT OR Apache-2.0 | https://github.com/niklasf/rust-btoi |
| `bufstream` | 0.1.4 | MIT/Apache-2.0 | https://github.com/alexcrichton/bufstream |
| `bumpalo` | 3.20.4 | MIT OR Apache-2.0 | https://github.com/fitzgen/bumpalo |
| `bytemuck` | 1.25.2 | Zlib OR Apache-2.0 OR MIT | https://github.com/Lokathor/bytemuck |
| `bytemuck_derive` | 1.12.1 | Zlib OR Apache-2.0 OR MIT | https://github.com/Lokathor/bytemuck |
| `byteorder` | 1.5.1 | Unlicense OR MIT | https://github.com/BurntSushi/byteorder |
| `byteorder-lite` | 0.1.0 | Unlicense OR MIT | https://github.com/image-rs/byteorder-lite |
| `bytes` | 1.12.2 | MIT | https://github.com/tokio-rs/bytes |
| `cast` | 0.3.0 | MIT OR Apache-2.0 | https://github.com/japaric/cast.rs |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | https://github.com/rust-lang/cfg-if |
| `chacha20` | 0.10.2 | MIT OR Apache-2.0 | https://github.com/RustCrypto/stream-ciphers |
| `chacha20poly1305` | 0.11.0 | Apache-2.0 OR MIT | https://github.com/RustCrypto/AEADs |
| `ciborium` | 0.2.2 | Apache-2.0 | https://github.com/enarx/ciborium |
| `ciborium-io` | 0.2.2 | Apache-2.0 | https://github.com/enarx/ciborium |
| `ciborium-ll` | 0.2.2 | Apache-2.0 | https://github.com/enarx/ciborium |
| `cipher` | 0.5.2 | MIT OR Apache-2.0 | https://github.com/RustCrypto/traits |
| `clap` | 4.6.10 | MIT OR Apache-2.0 | https://github.com/clap-rs/clap |
| `clap_builder` | 4.6.10 | MIT OR Apache-2.0 | https://github.com/clap-rs/clap |
| `clap_lex` | 1.1.2 | MIT OR Apache-2.0 | https://github.com/clap-rs/clap |
| `cmov` | 0.5.4 | Apache-2.0 OR MIT | https://github.com/RustCrypto/utils |
| `color_quant` | 1.1.0 | MIT | https://github.com/image-rs/color_quant.git |
| `concurrent-queue` | 2.5.0 | Apache-2.0 OR MIT | https://github.com/smol-rs/concurrent-queue |
| `const-oid` | 0.10.3 | Apache-2.0 OR MIT | https://github.com/RustCrypto/formats |
| `convert_case` | 0.10.0 | MIT | https://github.com/rutrum/convert-case |
| `convert_case` | 0.11.0 | MIT | https://github.com/rutrum/convert-case |
| `core_detect` | 1.0.0 | MIT/Apache-2.0 | https://github.com/thomcc/core_detect |
| `core_maths` | 0.1.1 | MIT | https://github.com/robertbastian/core_maths |
| `cpufeatures` | 0.2.17 | MIT OR Apache-2.0 | https://github.com/RustCrypto/utils |
| `cpufeatures` | 0.3.2 | MIT OR Apache-2.0 | https://github.com/RustCrypto/utils |
| `crc32fast` | 1.5.6 | MIT OR Apache-2.0 | https://github.com/srijs/rust-crc32fast |
| `criterion` | 0.8.2 | Apache-2.0 OR MIT | https://github.com/criterion-rs/criterion.rs |
| `criterion-plot` | 0.8.2 | Apache-2.0 OR MIT | https://github.com/criterion-rs/criterion.rs |
| `crossbeam-channel` | 0.5.17 | MIT OR Apache-2.0 | https://github.com/crossbeam-rs/crossbeam |
| `crossbeam-deque` | 0.8.8 | MIT OR Apache-2.0 | https://github.com/crossbeam-rs/crossbeam |
| `crossbeam-epoch` | 0.9.21 | MIT OR Apache-2.0 | https://github.com/crossbeam-rs/crossbeam |
| `crossbeam-queue` | 0.3.14 | MIT OR Apache-2.0 | https://github.com/crossbeam-rs/crossbeam |
| `crossbeam-utils` | 0.8.23 | MIT OR Apache-2.0 | https://github.com/crossbeam-rs/crossbeam |
| `crypto-common` | 0.1.7 | MIT OR Apache-2.0 | https://github.com/RustCrypto/traits |
| `crypto-common` | 0.2.2 | MIT OR Apache-2.0 | https://github.com/RustCrypto/traits |
| `ctutils` | 0.4.9 | Apache-2.0 OR MIT | https://github.com/RustCrypto/utils |
| `cursor-icon` | 1.2.0 | MIT OR Apache-2.0 OR Zlib | https://github.com/rust-windowing/cursor-icon |
| `curve25519-dalek` | 5.1.0 | BSD-3-Clause | https://github.com/dalek-cryptography/curve25519-dalek/tree/main/curve25519-dalek |
| `curve25519-dalek-derive` | 0.1.1 | MIT/Apache-2.0 | https://github.com/dalek-cryptography/curve25519-dalek |
| `darling` | 0.23.0 | MIT | https://github.com/TedDriggs/darling |
| `darling_core` | 0.23.0 | MIT | https://github.com/TedDriggs/darling |
| `darling_macro` | 0.23.0 | MIT | https://github.com/TedDriggs/darling |
| `data-url` | 0.3.2 | MIT OR Apache-2.0 | https://github.com/servo/rust-url |
| `der` | 0.8.3 | Apache-2.0 OR MIT | https://github.com/RustCrypto/formats |
| `deranged` | 0.5.9 | MIT OR Apache-2.0 | https://github.com/jhpratt/deranged |
| `derive_more` | 2.1.1 | MIT | https://github.com/JelteF/derive_more |
| `derive_more-impl` | 2.1.1 | MIT | https://github.com/JelteF/derive_more |
| `derive_utils` | 0.16.0 | Apache-2.0 OR MIT | https://github.com/taiki-e/derive_utils |
| `digest` | 0.10.7 | MIT OR Apache-2.0 | https://github.com/RustCrypto/traits |
| `digest` | 0.11.3 | MIT OR Apache-2.0 | https://github.com/RustCrypto/traits |
| `displaydoc` | 0.2.7 | MIT OR Apache-2.0 | https://github.com/yaahc/displaydoc |
| `dryoc` | 2.1.2 | MIT | https://github.com/brndnmtthws/dryoc |
| `dunce` | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 | https://gitlab.com/kornelski/dunce |
| `dyn-clone` | 1.0.20 | MIT OR Apache-2.0 | https://github.com/dtolnay/dyn-clone |
| `ed25519` | 3.0.0 | Apache-2.0 OR MIT | https://github.com/RustCrypto/signatures |
| `ed25519-dalek` | 3.0.0 | BSD-3-Clause | https://github.com/dalek-cryptography/curve25519-dalek/tree/main/ed25519-dalek |
| `either` | 1.19.0 | MIT OR Apache-2.0 | https://github.com/rayon-rs/either |
| `enumn` | 0.1.14 | MIT OR Apache-2.0 | https://github.com/dtolnay/enumn |
| `equator` | 0.4.2 | MIT | https://github.com/sarah-ek/equator/ |
| `equator-macro` | 0.4.2 | MIT | https://github.com/sarah-ek/equator/ |
| `equivalent` | 1.0.3 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/equivalent |
| `etagere` | 0.2.15 | MIT/Apache-2.0 | https://github.com/nical/etagere |
| `euclid` | 0.22.14 | MIT OR Apache-2.0 | https://github.com/servo/euclid |
| `event-listener` | 5.4.2 | Apache-2.0 OR MIT | https://github.com/smol-rs/event-listener |
| `event-listener-strategy` | 0.5.4 | Apache-2.0 OR MIT | https://github.com/smol-rs/event-listener-strategy |
| `exr` | 1.74.3 | BSD-3-Clause | https://github.com/johannesvollmer/exrs |
| `fallible-iterator` | 0.2.0 | MIT/Apache-2.0 | https://github.com/sfackler/rust-fallible-iterator |
| `fallible-iterator` | 0.3.0 | MIT/Apache-2.0 | https://github.com/sfackler/rust-fallible-iterator |
| `fallible-streaming-iterator` | 0.1.9 | MIT/Apache-2.0 | https://github.com/sfackler/fallible-streaming-iterator |
| `fancy-regex` | 0.16.2 | MIT | https://github.com/fancy-regex/fancy-regex |
| `fastrand` | 2.5.0 | Apache-2.0 OR MIT | https://github.com/smol-rs/fastrand |
| `fax` | 0.2.7 | MIT | https://github.com/pdf-rs/fax |
| `fdeflate` | 0.3.7 | MIT OR Apache-2.0 | https://github.com/image-rs/fdeflate |
| `fixedbitset` | 0.5.9 | MIT OR Apache-2.0 | https://github.com/petgraph/fixedbitset |
| `flate2` | 1.1.11 | MIT OR Apache-2.0 | https://github.com/rust-lang/flate2-rs |
| `float-cmp` | 0.9.0 | MIT | https://github.com/mikedilger/float-cmp |
| `fluent-bundle` | 0.16.0 | Apache-2.0 OR MIT | https://github.com/projectfluent/fluent-rs |
| `fluent-langneg` | 0.13.1 | Apache-2.0 OR MIT | https://github.com/projectfluent/fluent-langneg-rs |
| `fluent-syntax` | 0.12.0 | Apache-2.0 OR MIT | https://github.com/projectfluent/fluent-rs |
| `flume` | 0.12.0 | Apache-2.0/MIT | https://github.com/zesterer/flume |
| `fnv` | 1.0.7 | Apache-2.0 / MIT | https://github.com/servo/rust-fnv |
| `foldhash` | 0.1.5 | Zlib | https://github.com/orlp/foldhash |
| `foldhash` | 0.2.0 | Zlib | https://github.com/orlp/foldhash |
| `font-types` | 0.12.7 | MIT OR Apache-2.0 | https://github.com/googlefonts/fontations |
| `fontdb` | 0.24.0 | MIT | https://github.com/RazrFalcon/fontdb |
| `form_urlencoded` | 1.2.3 | MIT OR Apache-2.0 | https://github.com/servo/rust-url |
| `futures` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-channel` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-concurrency` | 7.7.1 | MIT OR Apache-2.0 | https://github.com/yoshuawuyts/futures-concurrency |
| `futures-core` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-executor` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-io` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-lite` | 2.7.0 | Apache-2.0 OR MIT | https://github.com/smol-rs/futures-lite |
| `futures-macro` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-sink` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-task` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `futures-util` | 0.3.34 | MIT OR Apache-2.0 | https://github.com/rust-lang/futures-rs |
| `generic-array` | 0.14.7 | MIT | https://github.com/fizyk20/generic-array.git |
| `getrandom` | 0.3.4 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| `getrandom` | 0.4.4 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| `gif` | 0.14.2 | MIT OR Apache-2.0 | https://github.com/image-rs/image-gif |
| `gpui` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui-macros` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_bench_metrics` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_derive_refineable` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_http_client` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_platform` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_platform_windows` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_refineable` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_renderer_d3d11` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_scheduler` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_shared_string` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_sum_tree` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `gpui_util` | 0.3.0 | Apache-2.0 | https://github.com/zed-industries/gpui |
| `half` | 2.7.1 | MIT OR Apache-2.0 | https://github.com/VoidStarKat/half-rs |
| `harfrust` | 0.12.0 | MIT | https://github.com/harfbuzz/harfrust |
| `hash32` | 0.3.1 | MIT OR Apache-2.0 | https://github.com/japaric/hash32 |
| `hashbrown` | 0.15.5 | MIT OR Apache-2.0 | https://github.com/rust-lang/hashbrown |
| `hashbrown` | 0.16.1 | MIT OR Apache-2.0 | https://github.com/rust-lang/hashbrown |
| `hashbrown` | 0.17.2 | MIT OR Apache-2.0 | https://github.com/rust-lang/hashbrown |
| `hashlink` | 0.12.3 | MIT OR Apache-2.0 | https://github.com/djc/hashlink |
| `heapless` | 0.9.4 | MIT OR Apache-2.0 | https://github.com/rust-embedded/heapless |
| `heck` | 0.5.0 | MIT OR Apache-2.0 | https://github.com/withoutboats/heck |
| `hex` | 0.4.3 | MIT OR Apache-2.0 | https://github.com/KokaKiwi/rust-hex |
| `hmac` | 0.13.0 | MIT OR Apache-2.0 | https://github.com/RustCrypto/MACs |
| `home` | 0.5.12 | MIT OR Apache-2.0 | https://github.com/rust-lang/cargo |
| `http` | 1.6.0 | MIT OR Apache-2.0 | https://github.com/hyperium/http |
| `http-body` | 1.1.0 | MIT | https://github.com/hyperium/http-body |
| `httparse` | 1.10.1 | MIT OR Apache-2.0 | https://github.com/seanmonstar/httparse |
| `hybrid-array` | 0.4.16 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hybrid-array |
| `icu_collections` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_locale_core` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_locale_fallback` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_locale_fallback_data` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_normalizer` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_normalizer_data` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_properties` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_properties_data` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_provider` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_segmenter` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `icu_segmenter_data` | 2.4.0 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `ident_case` | 1.0.1 | MIT/Apache-2.0 | https://github.com/TedDriggs/ident_case |
| `idna` | 1.1.0 | MIT OR Apache-2.0 | https://github.com/servo/rust-url/ |
| `idna_adapter` | 1.2.2 | Apache-2.0 OR MIT | https://github.com/hsivonen/idna_adapter |
| `image` | 0.25.10 | MIT OR Apache-2.0 | https://github.com/image-rs/image |
| `image-webp` | 0.2.5 | MIT OR Apache-2.0 | https://github.com/image-rs/image-webp |
| `imagesize` | 0.15.0 | MIT | https://github.com/Roughsketch/imagesize |
| `imara-diff` | 0.2.0 | Apache-2.0 | https://github.com/pascalkuthe/imara-diff |
| `imgref` | 1.12.3 | CC0-1.0 OR Apache-2.0 | https://github.com/kornelski/imgref |
| `indexmap` | 2.15.0 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/indexmap |
| `inout` | 0.2.6 | MIT OR Apache-2.0 | https://github.com/RustCrypto/utils |
| `intl-memoizer` | 0.5.3 | Apache-2.0 OR MIT | https://github.com/projectfluent/fluent-rs |
| `intl_pluralrules` | 7.0.2 | Apache-2.0/MIT | https://github.com/zbraniecki/pluralrules |
| `inventory` | 0.3.26 | MIT OR Apache-2.0 | https://github.com/dtolnay/inventory |
| `io-enum` | 1.3.0 | Apache-2.0 OR MIT | https://github.com/taiki-e/io-enum |
| `itertools` | 0.13.0 | MIT OR Apache-2.0 | https://github.com/rust-itertools/itertools |
| `itertools` | 0.14.0 | MIT OR Apache-2.0 | https://github.com/rust-itertools/itertools |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa |
| `jiff` | 0.2.46 | Unlicense OR MIT | https://github.com/BurntSushi/jiff |
| `jiff-core` | 0.1.8 | Unlicense OR MIT | https://github.com/BurntSushi/jiff |
| `jiff-static` | 0.2.46 | Unlicense OR MIT | https://github.com/BurntSushi/jiff |
| `jiff-tzdb` | 0.1.10 | Unlicense OR MIT | https://github.com/BurntSushi/jiff |
| `jiff-tzdb-platform` | 0.1.3 | Unlicense OR MIT | https://github.com/BurntSushi/jiff |
| `keccak` | 0.2.4 | Apache-2.0 OR MIT | https://github.com/RustCrypto/sponges |
| `kurbo` | 0.13.1 | Apache-2.0 OR MIT | https://github.com/linebender/kurbo |
| `lazy_static` | 1.5.1 | MIT OR Apache-2.0 | https://github.com/rust-lang-nursery/lazy-static.rs |
| `lebe` | 0.5.3 | BSD-3-Clause | https://github.com/johannesvollmer/lebe |
| `libc` | 0.2.191 | MIT OR Apache-2.0 | https://github.com/rust-lang/libc |
| `libm` | 0.2.16 | MIT | https://github.com/rust-lang/compiler-builtins |
| `libsqlite3-sys` | 0.41.0 | MIT | https://github.com/rusqlite/rusqlite |
| `litemap` | 0.8.3 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `lock_api` | 0.4.14 | MIT OR Apache-2.0 | https://github.com/Amanieu/parking_lot |
| `log` | 0.4.35 | MIT OR Apache-2.0 | https://github.com/rust-lang/log |
| `loop9` | 0.1.5 | MIT | https://gitlab.com/kornelski/loop9.git |
| `lru` | 0.18.5 | MIT | https://github.com/jeromefroe/lru-rs.git |
| `lyon_geom` | 1.0.20 | MIT OR Apache-2.0 | https://github.com/nical/lyon |
| `lyon_path` | 1.0.19 | MIT OR Apache-2.0 | https://github.com/nical/lyon |
| `maybe-rayon` | 0.1.1 | MIT | https://github.com/shssoichiro/maybe-rayon |
| `md-5` | 0.11.0 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hashes |
| `memchr` | 2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr |
| `memmap2` | 0.9.12 | MIT OR Apache-2.0 | https://github.com/RazrFalcon/memmap2-rs |
| `miniz_oxide` | 0.8.9 | MIT OR Zlib OR Apache-2.0 | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| `miniz_oxide` | 0.9.1 | MIT OR Zlib OR Apache-2.0 | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| `mio` | 1.2.6 | MIT | https://github.com/tokio-rs/mio |
| `miow` | 0.6.1 | MIT OR Apache-2.0 | https://github.com/yoshuawuyts/miow |
| `moxcms` | 0.8.2 | BSD-3-Clause OR Apache-2.0 | https://github.com/awxkee/moxcms.git |
| `multiversion` | 0.8.1 | MIT OR Apache-2.0 | https://github.com/calebzulawski/multiversion |
| `multiversion-macros` | 0.8.1 | MIT OR Apache-2.0 | https://github.com/calebzulawski/multiversion |
| `mysql` | 28.0.4 | MIT/Apache-2.0 | https://github.com/blackbeam/rust-mysql-simple |
| `mysql_common` | 0.37.3 | MIT OR Apache-2.0 | https://github.com/blackbeam/rust_mysql_common |
| `named_pipe` | 0.4.1 | MIT OR Apache-2.0 | https://github.com/blackbeam/named_pipe |
| `native-tls` | 0.2.18 | MIT OR Apache-2.0 | https://github.com/rust-native-tls/rust-native-tls |
| `new_debug_unreachable` | 1.0.6 | MIT | https://github.com/mbrubeck/rust-debug-unreachable |
| `no_std_io2` | 0.9.4 | Apache-2.0 OR MIT | https://github.com/wcampbell0x2a/no-std-io2 |
| `nom` | 8.0.0 | MIT | https://github.com/rust-bakery/nom |
| `noop_proc_macro` | 0.3.0 | MIT | https://github.com/lu-zero/noop_proc_macro |
| `notify` | 9.0.1 | CC0-1.0 | https://github.com/notify-rs/notify.git |
| `notify-types` | 2.3.1 | MIT OR Apache-2.0 | https://github.com/notify-rs/notify.git |
| `ntapi` | 0.4.3 | Apache-2.0 OR MIT | https://github.com/MSxDOS/ntapi |
| `nu-ansi-term` | 0.50.3 | MIT | https://github.com/nushell/nu-ansi-term |
| `nucleo-matcher` | 0.3.1 | MPL-2.0 | https://github.com/helix-editor/nucleo |
| `num-bigint` | 0.4.8 | MIT OR Apache-2.0 | https://github.com/rust-num/num-bigint |
| `num-conv` | 0.2.2 | MIT OR Apache-2.0 | https://github.com/jhpratt/num-conv |
| `num-derive` | 0.4.2 | MIT OR Apache-2.0 | https://github.com/rust-num/num-derive |
| `num-integer` | 0.1.47 | MIT OR Apache-2.0 | https://github.com/rust-num/num-integer |
| `num-rational` | 0.4.2 | MIT OR Apache-2.0 | https://github.com/rust-num/num-rational |
| `num-traits` | 0.2.19 | MIT OR Apache-2.0 | https://github.com/rust-num/num-traits |
| `num_cpus` | 1.17.0 | MIT OR Apache-2.0 | https://github.com/seanmonstar/num_cpus |
| `once_cell` | 1.21.4 | MIT OR Apache-2.0 | https://github.com/matklad/once_cell |
| `oorandom` | 11.1.5 | MIT | https://hg.sr.ht/~icefox/oorandom |
| `page_size` | 0.6.0 | MIT/Apache-2.0 | https://github.com/Elzair/page_size_rs |
| `parking` | 2.2.1 | Apache-2.0 OR MIT | https://github.com/smol-rs/parking |
| `parking_lot` | 0.12.5 | MIT OR Apache-2.0 | https://github.com/Amanieu/parking_lot |
| `parking_lot_core` | 0.9.12 | MIT OR Apache-2.0 | https://github.com/Amanieu/parking_lot |
| `paste` | 1.0.15 | MIT OR Apache-2.0 | https://github.com/dtolnay/paste |
| `pastey` | 0.1.1 | MIT OR Apache-2.0 | https://github.com/as1100k/pastey |
| `pastey` | 0.2.3 | MIT OR Apache-2.0 | https://github.com/as1100k/pastey |
| `pem` | 4.0.1 | MIT | https://github.com/jcreekmore/pem-rs.git |
| `pem-rfc7468` | 1.0.0 | Apache-2.0 OR MIT | https://github.com/RustCrypto/formats |
| `percent-encoding` | 2.3.2 | MIT OR Apache-2.0 | https://github.com/servo/rust-url/ |
| `phf` | 0.13.1 | MIT | https://github.com/rust-phf/rust-phf |
| `phf_shared` | 0.13.1 | MIT | https://github.com/rust-phf/rust-phf |
| `pico-args` | 0.5.0 | MIT | https://github.com/RazrFalcon/pico-args |
| `pin-project` | 1.2.0 | Apache-2.0 OR MIT | https://github.com/taiki-e/pin-project |
| `pin-project-internal` | 1.2.0 | Apache-2.0 OR MIT | https://github.com/taiki-e/pin-project |
| `pin-project-lite` | 0.2.19 | Apache-2.0 OR MIT | https://github.com/taiki-e/pin-project-lite |
| `piper` | 0.2.5 | MIT OR Apache-2.0 | https://github.com/smol-rs/piper |
| `plotters` | 0.3.7 | MIT | https://github.com/plotters-rs/plotters |
| `plotters-backend` | 0.3.7 | MIT | https://github.com/plotters-rs/plotters |
| `plotters-svg` | 0.3.7 | MIT | https://github.com/plotters-rs/plotters.git |
| `png` | 0.18.1 | MIT OR Apache-2.0 | https://github.com/image-rs/image-png |
| `polling` | 3.12.0 | Apache-2.0 OR MIT | https://github.com/smol-rs/polling |
| `pollster` | 0.2.5 | Apache-2.0/MIT | https://github.com/zesterer/pollster |
| `pollster` | 0.4.0 | Apache-2.0/MIT | https://github.com/zesterer/pollster |
| `poly1305` | 0.9.1 | Apache-2.0 OR MIT | https://github.com/RustCrypto/universal-hashes |
| `polycool` | 0.4.0 | MIT OR Apache-2.0 | https://github.com/linebender/kurbo |
| `postage` | 0.5.0 | MIT | https://github.com/austinjones/postage-rs |
| `postgres-native-tls` | 0.5.3 | MIT OR Apache-2.0 | https://github.com/rust-postgres/rust-postgres |
| `postgres-protocol` | 0.6.13 | MIT OR Apache-2.0 | https://github.com/rust-postgres/rust-postgres |
| `postgres-types` | 0.2.15 | MIT OR Apache-2.0 | https://github.com/rust-postgres/rust-postgres |
| `potential_utf` | 0.1.6 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `powerfmt` | 0.2.1 | MIT OR Apache-2.0 | https://github.com/jhpratt/powerfmt |
| `ppv-lite86` | 0.2.21 | MIT OR Apache-2.0 | https://github.com/cryptocorrosion/cryptocorrosion |
| `proc-macro-crate` | 3.5.0 | MIT OR Apache-2.0 | https://github.com/bkchr/proc-macro-crate |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 |
| `profiling` | 1.0.18 | MIT OR Apache-2.0 | https://github.com/aclysma/profiling |
| `profiling-procmacros` | 1.0.18 | MIT OR Apache-2.0 | https://github.com/aclysma/profiling |
| `proptest` | 1.12.0 | MIT OR Apache-2.0 | https://github.com/proptest-rs/proptest |
| `proptest-macro` | 0.6.0 | MIT OR Apache-2.0 | https://github.com/proptest-rs/proptest |
| `pulldown-cmark` | 0.13.6 | MIT | https://github.com/raphlinus/pulldown-cmark |
| `pxfm` | 0.2.2 | BSD-3-Clause OR Apache-2.0 | https://github.com/awxkee/pxfm |
| `qoi` | 0.4.1 | MIT/Apache-2.0 | https://github.com/aldanor/qoi-rust |
| `quick-error` | 1.2.3 | MIT/Apache-2.0 | http://github.com/tailhook/quick-error |
| `quick-error` | 2.0.1 | MIT/Apache-2.0 | http://github.com/tailhook/quick-error |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | https://github.com/dtolnay/quote |
| `rand` | 0.10.5 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand` | 0.9.5 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_chacha` | 0.9.0 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_core` | 0.10.1 | MIT OR Apache-2.0 | https://github.com/rust-random/rand_core |
| `rand_core` | 0.9.5 | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `rand_xorshift` | 0.5.0 | MIT OR Apache-2.0 | https://github.com/rust-random/rngs |
| `rav1e` | 0.8.1 | BSD-2-Clause | https://github.com/xiph/rav1e/ |
| `ravif` | 0.13.0 | BSD-3-Clause | https://github.com/kornelski/cavif-rs |
| `raw-window-handle` | 0.6.2 | MIT OR Apache-2.0 OR Zlib | https://github.com/rust-windowing/raw-window-handle |
| `rayon` | 1.12.0 | MIT OR Apache-2.0 | https://github.com/rayon-rs/rayon |
| `rayon-core` | 1.13.0 | MIT OR Apache-2.0 | https://github.com/rayon-rs/rayon |
| `read-fonts` | 0.41.0 | MIT OR Apache-2.0 | https://github.com/googlefonts/fontations |
| `ref-cast` | 1.0.27 | MIT OR Apache-2.0 | https://github.com/dtolnay/ref-cast |
| `ref-cast-impl` | 1.0.27 | MIT OR Apache-2.0 | https://github.com/dtolnay/ref-cast |
| `regex` | 1.13.2 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex |
| `regex-automata` | 0.4.19 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex |
| `regex-syntax` | 0.8.12 | MIT OR Apache-2.0 | https://github.com/rust-lang/regex |
| `resvg` | 0.49.0 | Apache-2.0 OR MIT | https://github.com/linebender/resvg |
| `rgb` | 0.8.53 | MIT | https://github.com/kornelski/rust-rgb |
| `roxmltree` | 0.21.3 | MIT OR Apache-2.0 | https://github.com/RazrFalcon/roxmltree |
| `rusqlite` | 0.44.0 | MIT | https://github.com/rusqlite/rusqlite |
| `rustc-demangle` | 0.1.28 | MIT/Apache-2.0 | https://github.com/rust-lang/rustc-demangle |
| `rustc-hash` | 2.1.5 | Apache-2.0 OR MIT | https://github.com/rust-lang/rustc-hash |
| `rustls-pki-types` | 1.16.0 | MIT OR Apache-2.0 | https://github.com/rustls/pki-types |
| `rustversion` | 1.0.23 | MIT OR Apache-2.0 | https://github.com/dtolnay/rustversion |
| `rusty-fork` | 0.3.1 | MIT/Apache-2.0 | https://github.com/altsysrq/rusty-fork |
| `ryu` | 1.0.23 | Apache-2.0 OR BSL-1.0 | https://github.com/dtolnay/ryu |
| `same-file` | 1.0.6 | Unlicense/MIT | https://github.com/BurntSushi/same-file |
| `saturating` | 0.1.0 | MIT | https://github.com/breeswish/saturating-rs |
| `schannel` | 0.1.31 | MIT | https://github.com/steffengy/schannel-rs |
| `schemars` | 1.2.3 | MIT | https://github.com/GREsau/schemars |
| `schemars_derive` | 1.2.3 | MIT | https://github.com/GREsau/schemars |
| `scopeguard` | 1.2.0 | MIT OR Apache-2.0 | https://github.com/bluss/scopeguard |
| `seahash` | 4.1.0 | MIT | https://gitlab.redox-os.org/redox-os/seahash |
| `self_cell` | 1.3.0 | Apache-2.0 OR GPL-2.0-only | https://github.com/Voultapher/self_cell |
| `semver` | 1.0.28 | MIT OR Apache-2.0 | https://github.com/dtolnay/semver |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_derive_internals` | 0.30.0 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| `serde_spanned` | 1.1.3 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `serde_urlencoded` | 0.7.1 | MIT/Apache-2.0 | https://github.com/nox/serde_urlencoded |
| `sha1` | 0.10.7 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hashes |
| `sha1_smol` | 1.0.1 | BSD-3-Clause | https://github.com/mitsuhiko/sha1-smol |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hashes |
| `sha2` | 0.11.3 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hashes |
| `sharded-slab` | 0.1.7 | MIT | https://github.com/hawkw/sharded-slab |
| `signature` | 3.0.0 | Apache-2.0 OR MIT | https://github.com/RustCrypto/traits |
| `simd-adler32` | 0.3.10 | MIT | https://github.com/mcountryman/simd-adler32 |
| `simd_helpers` | 0.1.1 | MIT | https://github.com/lu-zero/simd_helpers |
| `simplecss` | 0.2.2 | Apache-2.0 OR MIT | https://github.com/linebender/simplecss |
| `siphasher` | 1.0.5 | MIT OR Apache-2.0 | https://github.com/jedisct1/rust-siphash |
| `skrifa` | 0.44.0 | MIT OR Apache-2.0 | https://github.com/googlefonts/fontations |
| `slab` | 0.4.12 | MIT | https://github.com/tokio-rs/slab |
| `slotmap` | 1.1.1 | Zlib | https://github.com/orlp/slotmap |
| `smallvec` | 1.16.6 | MIT OR Apache-2.0 | https://github.com/smallvec/smallvec |
| `smol_str` | 0.3.7 | MIT OR Apache-2.0 | https://github.com/rust-lang/rust-analyzer/tree/master/lib/smol_str |
| `socket2` | 0.6.7 | MIT OR Apache-2.0 | https://github.com/rust-lang/socket2 |
| `spin` | 0.10.1 | MIT | https://github.com/mvdnes/spin-rs.git |
| `spin` | 0.9.9 | MIT | https://github.com/mvdnes/spin-rs.git |
| `stable_deref_trait` | 1.2.1 | MIT OR Apache-2.0 | https://github.com/storyyeller/stable_deref_trait |
| `static_assertions` | 1.1.0 | MIT OR Apache-2.0 | https://github.com/nvzqz/static-assertions-rs |
| `streaming-iterator` | 0.1.9 | MIT OR Apache-2.0 | https://github.com/sfackler/streaming-iterator |
| `strict-num` | 0.1.1 | MIT | https://github.com/RazrFalcon/strict-num |
| `string-interner` | 0.19.0 | MIT/Apache-2.0 | https://github.com/robbepop/string-interner |
| `stringprep` | 0.1.5 | MIT/Apache-2.0 | https://github.com/sfackler/rust-stringprep |
| `strsim` | 0.11.1 | MIT | https://github.com/rapidfuzz/strsim-rs |
| `strum` | 0.28.0 | MIT | https://github.com/Peternator7/strum |
| `strum_macros` | 0.28.0 | MIT | https://github.com/Peternator7/strum |
| `subtle` | 2.6.1 | BSD-3-Clause | https://github.com/dalek-cryptography/subtle |
| `svg_fmt` | 0.4.5 | MIT/Apache-2.0 | https://github.com/nical/rust_debug |
| `svgtypes` | 0.16.2 | Apache-2.0 OR MIT | https://github.com/linebender/svgtypes |
| `symlink` | 0.1.0 | MIT/Apache-2.0 | https://gitlab.com/chris-morgan/symlink |
| `syn` | 2.0.119 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| `synstructure` | 0.14.0 | MIT | https://github.com/mystor/synstructure |
| `syntect` | 5.3.0 | MIT | https://github.com/trishume/syntect |
| `sysinfo` | 0.31.4 | MIT | https://github.com/GuillaumeGomez/sysinfo |
| `taffy` | 0.16.1 | MIT | https://github.com/DioxusLabs/taffy |
| `target-features` | 0.1.6 | MIT OR Apache-2.0 | https://github.com/calebzulawski/target-features |
| `tempfile` | 3.27.0 | MIT OR Apache-2.0 | https://github.com/Stebalien/tempfile |
| `thiserror` | 1.0.69 | MIT OR Apache-2.0 | https://github.com/dtolnay/thiserror |
| `thiserror` | 2.0.21 | MIT OR Apache-2.0 | https://github.com/dtolnay/thiserror |
| `thiserror-impl` | 1.0.69 | MIT OR Apache-2.0 | https://github.com/dtolnay/thiserror |
| `thiserror-impl` | 2.0.21 | MIT OR Apache-2.0 | https://github.com/dtolnay/thiserror |
| `thread_local` | 1.1.10 | MIT OR Apache-2.0 | https://github.com/Amanieu/thread_local-rs |
| `tiff` | 0.11.3 | MIT | https://github.com/image-rs/image-tiff |
| `time` | 0.3.55 | MIT OR Apache-2.0 | https://github.com/time-rs/time |
| `time-core` | 0.1.9 | MIT OR Apache-2.0 | https://github.com/time-rs/time |
| `time-macros` | 0.2.32 | MIT OR Apache-2.0 | https://github.com/time-rs/time |
| `tiny-skia` | 0.12.0 | BSD-3-Clause | https://github.com/linebender/tiny-skia |
| `tiny-skia-path` | 0.12.0 | BSD-3-Clause | https://github.com/linebender/tiny-skia/tree/master/path |
| `tinystr` | 0.8.5 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `tinytemplate` | 1.2.1 | Apache-2.0 OR MIT | https://github.com/bheisler/TinyTemplate |
| `tinyvec` | 1.13.3 | Zlib OR Apache-2.0 OR MIT | https://github.com/Lokathor/tinyvec |
| `tokio` | 1.54.2 | MIT | https://github.com/tokio-rs/tokio |
| `tokio-native-tls` | 0.3.1 | MIT | https://github.com/tokio-rs/tls |
| `tokio-postgres` | 0.7.19 | MIT OR Apache-2.0 | https://github.com/rust-postgres/rust-postgres |
| `tokio-util` | 0.7.20 | MIT | https://github.com/tokio-rs/tokio |
| `toml` | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_datetime` | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_edit` | 0.25.21+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_parser` | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `toml_writer` | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 | https://github.com/toml-rs/toml |
| `tracing` | 0.1.45 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-appender` | 0.2.6 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-attributes` | 0.1.32 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-core` | 0.1.37 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-serde` | 0.2.1 | MIT | https://github.com/tokio-rs/tracing |
| `tracing-subscriber` | 0.3.24 | MIT | https://github.com/tokio-rs/tracing |
| `tree-sitter` | 0.27.3 | MIT | https://github.com/tree-sitter/tree-sitter |
| `tree-sitter-bash` | 0.25.1 | MIT | https://github.com/tree-sitter/tree-sitter-bash |
| `tree-sitter-c` | 0.24.2 | MIT | https://github.com/tree-sitter/tree-sitter-c |
| `tree-sitter-c-sharp` | 0.25.0 | MIT | https://github.com/tree-sitter/tree-sitter-c-sharp |
| `tree-sitter-cpp` | 0.23.4 | MIT | https://github.com/tree-sitter/tree-sitter-cpp |
| `tree-sitter-css` | 0.25.0 | MIT | https://github.com/tree-sitter/tree-sitter-css |
| `tree-sitter-go` | 0.25.0 | MIT | https://github.com/tree-sitter/tree-sitter-go |
| `tree-sitter-html` | 0.23.2 | MIT | https://github.com/tree-sitter/tree-sitter-html |
| `tree-sitter-java` | 0.23.5 | MIT | https://github.com/tree-sitter/tree-sitter-java |
| `tree-sitter-javascript` | 0.25.0 | MIT | https://github.com/tree-sitter/tree-sitter-javascript |
| `tree-sitter-json` | 0.24.8 | MIT | https://github.com/tree-sitter/tree-sitter-json |
| `tree-sitter-language` | 0.1.9 | MIT | https://github.com/tree-sitter/tree-sitter |
| `tree-sitter-md` | 0.5.4 | MIT | https://github.com/tree-sitter-grammars/tree-sitter-markdown |
| `tree-sitter-powershell` | 0.26.6 | MIT | https://github.com/airbus-cert/tree-sitter-powershell |
| `tree-sitter-python` | 0.25.0 | MIT | https://github.com/tree-sitter/tree-sitter-python |
| `tree-sitter-rust` | 0.24.2 | MIT | https://github.com/tree-sitter/tree-sitter-rust |
| `tree-sitter-sequel` | 0.3.13 | MIT | https://github.com/derekstride/tree-sitter-sql.git |
| `tree-sitter-toml-ng` | 0.7.0 | MIT | https://github.com/tree-sitter-grammars/tree-sitter-toml |
| `tree-sitter-typescript` | 0.23.2 | MIT | https://github.com/tree-sitter/tree-sitter-typescript |
| `tree-sitter-yaml` | 0.7.2 | MIT | https://github.com/tree-sitter-grammars/tree-sitter-yaml |
| `ttf-parser` | 0.25.1 | MIT OR Apache-2.0 | https://github.com/harfbuzz/ttf-parser |
| `twox-hash` | 2.1.5 | MIT | https://github.com/shepmaster/twox-hash |
| `type-map` | 0.5.1 | MIT/Apache-2.0 | https://github.com/kardeiz/type-map |
| `typenum` | 1.20.1 | MIT OR Apache-2.0 | https://github.com/paholg/typenum |
| `unarray` | 0.1.4 | MIT OR Apache-2.0 | https://github.com/cameron1024/unarray |
| `unic-langid` | 0.9.6 | MIT OR Apache-2.0 | https://github.com/zbraniecki/unic-locale |
| `unic-langid-impl` | 0.9.6 | MIT OR Apache-2.0 | https://github.com/zbraniecki/unic-locale |
| `unicase` | 2.10.0 | MIT OR Apache-2.0 | https://github.com/seanmonstar/unicase |
| `unicode-bidi` | 0.3.18 | MIT OR Apache-2.0 | https://github.com/servo/unicode-bidi |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident |
| `unicode-normalization` | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/unicode-rs/unicode-normalization |
| `unicode-properties` | 0.1.3 | MIT/Apache-2.0 | https://github.com/unicode-rs/unicode-properties |
| `unicode-script` | 0.5.9 | MIT OR Apache-2.0 | https://github.com/unicode-rs/unicode-script |
| `unicode-segmentation` | 1.14.0 | MIT OR Apache-2.0 | https://github.com/unicode-rs/unicode-segmentation |
| `unicode-vo` | 0.1.0 | MIT/Apache-2.0 | https://github.com/RazrFalcon/unicode-vo |
| `unicode-width` | 0.2.3 | MIT OR Apache-2.0 | https://github.com/unicode-rs/unicode-width |
| `universal-hash` | 0.6.1 | MIT OR Apache-2.0 | https://github.com/RustCrypto/traits |
| `ureq` | 3.6.0 | MIT OR Apache-2.0 | https://github.com/algesten/ureq |
| `ureq-proto` | 0.7.2 | MIT OR Apache-2.0 | https://github.com/algesten/ureq-proto |
| `url` | 2.5.9 | MIT OR Apache-2.0 | https://github.com/servo/rust-url |
| `usvg` | 0.49.0 | Apache-2.0 OR MIT | https://github.com/linebender/resvg |
| `utf8-zero` | 0.8.1 | MIT OR Apache-2.0 | https://github.com/algesten/utf8-zero |
| `utf8_iter` | 1.1.0 | Apache-2.0 OR MIT | https://github.com/hsivonen/utf8_iter |
| `utf_types` | 1.0.0 | Apache-2.0 OR MIT | https://github.com/hsivonen/utf_types |
| `uuid` | 1.29.3 | Apache-2.0 OR MIT | https://github.com/uuid-rs/uuid |
| `v_frame` | 0.3.9 | BSD-2-Clause | https://github.com/rust-av/v_frame |
| `vte` | 0.15.0 | Apache-2.0 OR MIT | https://github.com/alacritty/vte |
| `wait-timeout` | 0.2.1 | MIT/Apache-2.0 | https://github.com/alexcrichton/wait-timeout |
| `waker-fn` | 1.2.0 | Apache-2.0 OR MIT | https://github.com/smol-rs/waker-fn |
| `walkdir` | 2.5.1 | Unlicense/MIT | https://github.com/BurntSushi/walkdir |
| `wasm-bindgen` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen |
| `wasm-bindgen-macro` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/macro |
| `wasm-bindgen-macro-support` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/macro-support |
| `wasm-bindgen-shared` | 0.2.130 | MIT OR Apache-2.0 | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/shared |
| `wasmi` | 2.0.6 | MIT/Apache-2.0 | https://github.com/wasmi-labs/wasmi |
| `wasmi_collections` | 2.0.6 | MIT/Apache-2.0 | https://github.com/wasmi-labs/wasmi |
| `wasmi_core` | 2.0.6 | MIT/Apache-2.0 | https://github.com/wasmi-labs/wasmi |
| `wasmi_ir` | 2.0.6 | MIT/Apache-2.0 | https://github.com/wasmi-labs/wasmi |
| `wasmparser` | 0.228.0 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/wasm-tools/tree/main/crates/wasmparser |
| `web-time` | 1.1.0 | MIT OR Apache-2.0 | https://github.com/daxpedda/web-time |
| `weezl` | 0.1.12 | MIT OR Apache-2.0 | https://github.com/image-rs/weezl |
| `which` | 8.0.7 | MIT | https://github.com/harryfei/which-rs.git |
| `whoami` | 2.1.3 | Apache-2.0 OR BSL-1.0 OR MIT | https://github.com/ardaku/whoami |
| `winapi` | 0.3.9 | MIT/Apache-2.0 | https://github.com/retep998/winapi-rs |
| `winapi-util` | 0.1.11 | Unlicense OR MIT | https://github.com/BurntSushi/winapi-util |
| `wincode` | 0.6.3 | Apache-2.0 | https://github.com/anza-xyz/wincode |
| `wincode-derive` | 0.5.1 | Apache-2.0 | https://github.com/anza-xyz/wincode |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows` | 0.57.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows` | 0.61.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows` | 0.62.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-capture` | 1.5.0 | MIT | https://github.com/NiiightmareXD/windows-capture |
| `windows-collections` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-collections` | 0.2.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-collections` | 0.3.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-core` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-core` | 0.57.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-core` | 0.61.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-core` | 0.62.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-future` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-future` | 0.2.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-future` | 0.3.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-implement` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-implement` | 0.57.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-implement` | 0.60.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-interface` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-interface` | 0.57.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-interface` | 0.59.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.1.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-link` | 0.2.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-numerics` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-numerics` | 0.2.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-numerics` | 0.3.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-reference` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-registry` | 0.6.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-result` | 0.1.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-result` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-result` | 0.3.4 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-result` | 0.4.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-strings` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-strings` | 0.4.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-strings` | 0.5.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-sys` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-sys` | 0.59.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-targets` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-threading` | 0.1.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-threading` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-threading` | 0.2.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows-time` | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `windows_x86_64_msvc` | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `winnow` | 1.0.5 | MIT | https://github.com/winnow-rs/winnow |
| `writeable` | 0.6.4 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `xmlwriter` | 0.1.0 | MIT | https://github.com/RazrFalcon/xmlwriter |
| `xxhash-rust` | 0.8.21 | BSL-1.0 | https://github.com/DoumanAsh/xxhash-rust |
| `y4m` | 0.8.0 | MIT | https://github.com/image-rs/y4m.git |
| `yaml-rust2` | 0.13.2 | MIT OR Apache-2.0 | https://github.com/Ethiraric/yaml-rust2 |
| `yoke` | 0.8.4 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `yoke-derive` | 0.8.4 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `zed-scap` | 0.3.0 | MIT | https://github.com/helmerapp/scap |
| `zerocopy` | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | https://github.com/google/zerocopy |
| `zerocopy-derive` | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | https://github.com/google/zerocopy |
| `zerofrom` | 0.1.8 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `zerofrom-derive` | 0.1.8 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `zeroize` | 1.9.2 | Apache-2.0 OR MIT | https://github.com/RustCrypto/utils |
| `zeroize_derive` | 1.5.0 | Apache-2.0 OR MIT | https://github.com/RustCrypto/utils |
| `zerotrie` | 0.2.5 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `zerovec` | 0.11.9 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `zerovec-derive` | 0.11.7 | Unicode-3.0 | https://github.com/unicode-org/icu4x |
| `zlib-rs` | 0.6.10 | Zlib | https://github.com/trifectatechfoundation/zlib-rs |
| `zmij` | 1.0.23 | MIT | https://github.com/dtolnay/zmij |
| `zune-core` | 0.5.5 | MIT OR Apache-2.0 OR Zlib | https://github.com/etemesi254/zune-image |
| `zune-inflate` | 0.2.55 | MIT OR Apache-2.0 OR Zlib | https://github.com/etemesi254/zune-image/tree/dev/crates/zune-inflate |
| `zune-jpeg` | 0.5.17 | MIT OR Apache-2.0 OR Zlib | https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg |
<!-- rust-crates:end -->
