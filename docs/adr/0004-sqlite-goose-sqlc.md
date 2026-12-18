# ADR-0004 : Pilote SQLite, goose et sqlc

- **Statut** : Remplacé en partie par [ADR-0011](./0011-migration-rust-skia.md) : `rusqlite` à la place du pilote et de sqlc ; le format des migrations goose est conservé (`crates/nexora-db/migrations`) ; pilote Go et sqlc retirés le 2026-12-18 (MIG-141)
- **Date** : 2026-12-15
- **Tâches** : FOUND-050, FOUND-051, FOUND-052

## Contexte

Les données locales (projets, tâches, notes, cache GitHub, index de recherche) sont stockées dans SQLite. Il faut un pilote Go, un outil de migrations et une façon d'écrire les requêtes.

## Options envisagées (pilote)

1. **`mattn/go-sqlite3`** : SQLite original en C, très rapide, mais exige CGO et un compilateur C sous Windows, complique la compilation croisée et la CI.
2. **`modernc.org/sqlite`** : SQLite traduit en Go pur, sans CGO, FTS5 inclus. Un peu plus lent que la version C.

## Décision

- **Pilote** : `modernc.org/sqlite` (v1.64.0).
- **Migrations** : `pressly/goose` v3, fichiers SQL embarqués dans le binaire (`internal/db/migrations`, `embed.FS`) et appliqués au démarrage par `goose.NewProvider`.
- **Requêtes** : écrites en SQL dans `internal/db/queries`, compilées en Go typé par `sqlc` (v1.31.1) dans `internal/db/sqlc`. Le code généré est versionné et la CI vérifie qu'il est à jour.
- **Réglages de connexion** : journal WAL, `foreign_keys` actif, `busy_timeout` de 5 s, `synchronous = NORMAL`.

## Mesures

Benchmarks `internal/db` (Intel Core i7-12700F, Windows 11, Go 1.27.5) :

| Mesure | Résultat |
|---|---|
| Insertion d'une ligne, dans une transaction | ~830 ns (≈ 1,2 million de lignes par seconde) |
| Recherche FTS5 par préfixe (`refact* AND pull`) sur 10 000 documents, 50 résultats | ~0,3 ms |

Ces performances dépassent largement les besoins prévus (quelques milliers de projets, quelques dizaines de milliers de notes et de tâches).

## Conséquences

- Aucun compilateur C n'est nécessaire pour construire l'application.
- `sqlc` n'est pas installé par `go install` (il dépend de CGO) : `task tools` télécharge un binaire officiel épinglé et vérifie son SHA-256.
- Une migration n'est jamais modifiée après publication : toute évolution est une nouvelle migration.
