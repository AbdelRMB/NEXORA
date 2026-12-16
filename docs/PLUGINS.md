# Extensions

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md), interface avec GPUI : [ADR-0012](./adr/0012-interface-gpui.md)) : ce document décrit la version actuelle (Go, Wails, React). La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

> Squelette : ce document sera complété avec l'implémentation.

Non implémentées (Phase 17).

## Migration vers Rust

Le runtime d'extensions WASM prévu (`wazero`, Phase 17) sera `wasmi` (interpréteur WebAssembly en Rust, MIT / Apache-2.0), choisi pour sa faible empreinte mémoire.
