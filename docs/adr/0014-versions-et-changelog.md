# ADR-0014 : Numéros de version et changelog

- **Statut** : Accepté
- **Date** : 2026-12-18
- **Tâche** : REL-030, REL-031

## Contexte

Les mises à jour automatiques (ADR-0013) comparent les versions en SemVer et choisissent le canal d'après la présence d'une préversion. Il faut donc des numéros de version réguliers, des tags qui les marquent dans l'historique, et un `CHANGELOG.md` à jour à chaque publication. Les commits suivent déjà Conventional Commits, en français.

Contraintes :

- La publication se fait depuis le poste du propriétaire, sans GitHub ni service externe.
- Le `CHANGELOG.md` s'adresse aux utilisateurs : il décrit ce qui change pour eux, pas les commits un par un.
- Les tâches `cargo xtask` restent rapides à compiler et sans dépendance lourde.

## Options envisagées

1. **git-cliff** : génère le changelog depuis les commits avec un modèle configurable ; un outil de plus à installer, et le résultat reste une liste de commits qu'il faut réécrire pour les utilisateurs.
2. **release-please** : propose les versions et le changelog par des pull requests GitHub ; lié à GitHub, que la publication n'utilise pas.
3. **Tâches `cargo xtask` maison** : `version` fixe la version et date le changelog, `changelog` produit un brouillon depuis les commits ; quelques centaines de lignes de Rust testées, sans dépendance.

## Décision

Option 3. Les versions sont en SemVer avec, pour seules préversions, `-alpha.N`, `-beta.N` et `-rc.N` (N ≥ 1), et chaque version publiée est marquée par un tag annoté `vX.Y.Z`.

- `cargo xtask version <X.Y.Z[-alpha.N|-beta.N|-rc.N]>` refuse une version mal formée ou qui ne suit pas la version actuelle, et refuse une section `[Non publié]` vide. Il met la version dans `[workspace.package]` de `Cargo.toml`, met `Cargo.lock` à jour pour les crates du workspace et déplace le contenu de `[Non publié]` sous `[X.Y.Z] - AAAA-MM-JJ`. Le commit, le tag et la publication restent des étapes manuelles qu'il affiche.
- `cargo xtask changelog [--since <ref>]` affiche le brouillon des changements depuis le dernier tag `v*` : `feat` dans *Ajouté*, `perf`, `refactor` et `revert` dans *Modifié*, `fix` dans *Corrigé*, `security` dans *Sécurité*, changements incompatibles signalés ; documentation, tests, build et maintenance seulement comptés. Le brouillon est relu et réécrit pour les utilisateurs avant d'entrer dans `CHANGELOG.md`.

## Conséquences

- Aucun outil à installer pour publier ; les règles de version sont vérifiées par des tests.
- Le changelog reste écrit à la main, au fil des fonctionnalités ; le brouillon sert à vérifier que rien n'a été oublié.
- Une préversion `-dev`, `-pre` ou avec métadonnées de build (`+…`) est refusée ; revoir la décision si un autre canal de publication apparaît.
