# ADR-0007 : Git en ligne de commande uniquement

- **Statut** : Accepté (reconduit dans la version Rust, [ADR-0011](./0011-migration-rust-skia.md))
- **Date** : 2026-12-16
- **Tâche** : GIT-006

## Contexte

Le module Git lit l'état des dépôts (statut, historique, diff, branches) et les modifie (stage, commit, push…). Il exécute déjà le Git installé sur l'ordinateur pour toutes les écritures : hooks, signature, Git Credential Manager et configuration de l'utilisateur ne sont respectés que par le vrai Git.

La question était d'utiliser une bibliothèque Go (`go-git`) pour certaines lectures, l'historique paginé et la lecture d'objets, afin d'éviter le coût de lancement d'un processus.

## Mesures

Dépôt synthétique de 5 000 commits sur 50 fichiers, Git 2.52 pour Windows, moyenne de 5 exécutions, sortie au format utilisé par NEXORA (`log -z --format=…`) :

| Lecture | Durée |
|---|---|
| Lancement seul (`git --version`) | 27 ms |
| Page 1 de l'historique (500 commits) | 33 ms |
| Page 9 (`--skip=4000`) | 43 ms |
| Historique d'un fichier (`--follow`) | 63 ms |
| Recherche dans les messages | 46 ms |
| Toutes les branches (`--all`) | 32 ms |
| Patch d'un commit (`show`) | 36 ms |

Le lancement du processus représente l'essentiel du temps : la lecture elle-même coûte entre 5 et 35 ms.

## Options envisagées

1. **Git CLI uniquement** : un seul comportement de référence, identique à celui de l'utilisateur dans son terminal (configuration, `insteadOf`, formats de dépôt, `safe.directory`). Coût : environ 30 ms par appel.
2. **`go-git` pour les lectures** : supprime le coût de lancement. Mais il ajoute une dépendance importante, diffère du CLI sur des cas réels (configuration incluse, formats récents, sparse-checkout, fsmonitor) et impose de vérifier en double chaque lecture.

## Décision

NEXORA utilise uniquement le Git en ligne de commande, lectures comprises.

Les mesures montrent qu'une page d'historique de 500 commits s'affiche en moins de 50 ms, bien en dessous du budget d'interface. Le coût fixe de lancement est absorbé par la pagination (500 commits par page) et par la file de rafraîchissement à concurrence bornée.

## Conséquences

- Un seul chemin d'exécution à tester et à sécuriser (`internal/git/exec.go` : arguments séparés, `--`, références validées, `GIT_LITERAL_PATHSPECS`).
- Les lectures très fréquentes doivent être regroupées : pas d'appel par ligne affichée.
- À revoir si un usage demande des milliers de lectures rapprochées (graphe des branches en Bêta, GIT-062) : mesurer alors avec `git cat-file --batch` (un seul processus) avant d'envisager une bibliothèque.
