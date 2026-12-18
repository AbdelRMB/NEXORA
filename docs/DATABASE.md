# Base de données

> Squelette : ce document sera complété avec l'implémentation.

Le schéma courant est défini par les migrations de `crates/nexora-db/migrations` (format de goose, repris de la version Go : [ADR-0004](./adr/0004-sqlite-goose-sqlc.md)).

| Migration | Contenu |
|---|---|
| `00001_init.sql` | Table `app_meta` (clé, valeur, date de mise à jour) |

## Implémentation (`nexora-db`)

- **Pilote** : `rusqlite` avec SQLite intégré au binaire (FTS5 inclus).
- **Migrations** : fichiers `-- +goose Up` de `crates/nexora-db/migrations/`, lus par un exécuteur écrit dans le projet, avec la même table `goose_db_version` que la version Go : une base qu'elle a créée est reprise sans conversion. Sauvegarde `VACUUM INTO` avant toute migration, refus d'une base plus récente.
- **Requêtes** : le SQL de la version Go, une fonction Rust typée par requête. Un test prépare toutes les requêtes sur une base migrée.
- **Connexions** : une connexion d'écriture (`BEGIN IMMEDIATE`) et des connexions en lecture seule ; WAL, clés étrangères, `busy_timeout`, `synchronous=NORMAL`.
