# ADR-0003 : Organisation des paquets Go et règles de couches

- **Statut** : Remplacé par [ADR-0011](./0011-migration-rust-skia.md) (crates Rust, règles vérifiées par `cargo xtask check-layers`) ; paquets Go retirés le 2026-12-18 (MIG-141)
- **Date** : 2026-12-15
- **Tâches** : FOUND-011, FOUND-012, FOUND-013

## Contexte

L'application couvre une vingtaine de domaines (projets, Git, GitHub, terminal…). Sans règles, les paquets finissent par s'importer mutuellement, ce qui rend les tests difficiles et provoque des cycles.

## Décision

Quatre couches, de la plus basse à la plus haute :

1. **Noyau** : `internal/core`. N'importe aucun autre paquet interne.
2. **Infrastructure** : `platform`, `db`, `process`, `secrets`. Importent le noyau et, au besoin, `platform`.
3. **Domaines** : `discovery`, `projects`, `git`, `github`, `terminal`, `knowledge`, `environments`, `files`, `search`, `workspaces`, `notifications`, `plugins`, `monitoring`, `settings`, `updates`. Importent le noyau et l'infrastructure, jamais un autre domaine sans que ce soit déclaré.
4. **Services liés** : `internal/app`. Seule couche vue par le frontend ; elle peut importer tous les paquets internes.

`cmd/nexora` est la racine de composition : il construit les services et n'est importé par personne.

Chaque paquet déclare, dans son `doc.go`, la ligne `// Allowed internal dependencies: …`. Deux contrôles l'appliquent en CI :

- `scripts/checklayers` compare le graphe des imports (`go list -json`) à ces déclarations ;
- `golangci-lint` (`depguard`) bloque en plus, dès l'éditeur, les deux erreurs les plus graves : un import depuis `core` et un import de `internal/app` par une couche inférieure.

## Conséquences

- Ajouter une dépendance entre paquets oblige à modifier un `doc.go`, ce qui rend le changement visible en revue.
- Un domaine qui a besoin d'un autre passe par une interface déclarée chez lui, implémentée ailleurs et injectée par `cmd/nexora`.
