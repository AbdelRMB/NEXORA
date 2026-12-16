# Base de données

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md), interface avec GPUI : [ADR-0012](./adr/0012-interface-gpui.md)) : ce document décrit la version actuelle (Go, Wails, React). La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

> Squelette : ce document sera complété avec l'implémentation.

Le schéma courant est défini par les migrations de `internal/db/migrations`. Pilote, réglages et outils : [ADR-0004](./adr/0004-sqlite-goose-sqlc.md).

| Migration | Contenu |
|---|---|
| `00001_init.sql` | Table `app_meta` (clé, valeur, date de mise à jour) |

## Migration vers Rust

- **Pilote** : `rusqlite` avec SQLite intégré au binaire (FTS5 inclus), à la place de `modernc.org/sqlite`.
- **Migrations** : les fichiers actuels (`-- +goose Up`) sont gardés tels quels dans `crates/nexora-db/migrations/`. Un exécuteur écrit dans le projet lit le même format et la même table `goose_db_version` : une base créée par la version Go est reprise sans conversion. Sauvegarde `VACUUM INTO` avant toute migration, refus d'une base plus récente, comme aujourd'hui.
- **Requêtes** : le SQL de `internal/db/queries` est repris ; chaque requête devient une fonction Rust typée. Un test prépare toutes les requêtes sur une base migrée, ce qui remplace la vérification faite par sqlc.
- **Connexions** : une connexion d'écriture (`BEGIN IMMEDIATE`) et des connexions en lecture seule ; mêmes réglages (WAL, clés étrangères, `busy_timeout`, `synchronous=NORMAL`), `cache_size` borné.
