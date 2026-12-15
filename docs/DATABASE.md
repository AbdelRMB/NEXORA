# Base de données

> Squelette : ce document sera complété avec l'implémentation.

Le schéma courant est défini par les migrations de `internal/db/migrations`. Pilote, réglages et outils : [ADR-0004](./adr/0004-sqlite-goose-sqlc.md).

| Migration | Contenu |
|---|---|
| `00001_init.sql` | Table `app_meta` (clé, valeur, date de mise à jour) |
