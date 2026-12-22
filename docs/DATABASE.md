# Base de données

> Squelette : ce document sera complété avec l'implémentation.

Le schéma courant est défini par les migrations de `crates/nexora-db/migrations`.

| Migration | Contenu |
|---|---|
| `00001_init.sql` | Table `app_meta` (clé, valeur, date de mise à jour) |

## Implémentation (`nexora-db`)

- **Pilote** : `rusqlite` avec SQLite intégré au binaire (FTS5 inclus).
- **Migrations** : fichiers SQL numérotés de `crates/nexora-db/migrations/` (sections `-- +migrate Up` et `-- +migrate Down`), lus par un exécuteur écrit dans le projet, qui note les versions appliquées dans une table. Sauvegarde `VACUUM INTO` avant toute migration, refus d'une base plus récente.
- **Requêtes** : une fonction Rust typée par requête. Un test prépare toutes les requêtes sur une base migrée.
- **Connexions** : une connexion d'écriture (`BEGIN IMMEDIATE`) et des connexions en lecture seule ; WAL, clés étrangères, `busy_timeout`, `synchronous=NORMAL`.
