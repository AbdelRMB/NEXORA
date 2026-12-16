# Contribuer à NEXORA

Merci de votre intérêt pour le projet. Ce document explique **comment** proposer une modification et **sous quelles conditions juridiques**.

## 1. Licence du projet

NEXORA est distribué sous la **[PolyForm Strict License 1.0.0](./LICENSE)**. Cette licence autorise l'utilisation du logiciel à des fins non commerciales, mais **n'autorise ni la modification ni la distribution** du logiciel.

La seule exception est la contribution par Pull Request, décrite ci-dessous.

## 2. Autorisation supplémentaire pour les contributions

En complément de la licence, et conformément à sa clause *No Other Rights* (qui permet au titulaire d'accorder d'autres licences), le titulaire des droits vous accorde l'autorisation limitée suivante :

1. Vous pouvez créer un fork du dépôt officiel sur GitHub et y modifier le logiciel **dans le seul but** de proposer ces modifications au dépôt officiel par une Pull Request.
2. Vous pouvez compiler et exécuter votre version modifiée **uniquement** pour tester votre contribution.
3. Vous ne pouvez pas utiliser votre version modifiée à d'autres fins, ni la distribuer, ni la publier ailleurs que dans la Pull Request et le fork qui la porte.
4. Cette autorisation prend fin pour une modification donnée dès que la Pull Request correspondante est fermée, fusionnée ou abandonnée ; le fork doit alors être supprimé ou resynchronisé avec le dépôt officiel.

Cette autorisation ne modifie pas le texte de la licence ; elle s'y ajoute.

## 3. Droits sur votre contribution

En soumettant une Pull Request, vous déclarez :

- être l'auteur de la contribution, ou disposer des droits nécessaires pour la soumettre ;
- que la contribution ne contient aucun code soumis à une licence incompatible (notamment GPL ou AGPL).

Vous accordez au titulaire des droits une licence perpétuelle, mondiale, gratuite, non exclusive et irrévocable d'utiliser, reproduire, modifier, distribuer et sous-licencier votre contribution, y compris sous une autre licence que celle du projet.

Le titulaire est libre d'accepter, de modifier ou de refuser toute contribution.

## 4. Processus

1. Ouvrez d'abord une issue pour discuter de la modification envisagée.
2. Créez une branche nommée `feat/…`, `fix/…`, `docs/…`, `refactor/…`, `chore/…` ou `security/…`.
3. Rattachez la branche et la Pull Request à un identifiant de la roadmap quand il existe (pied de commit `Refs: GIT-012`).
4. Respectez la convention [Conventional Commits](https://www.conventionalcommits.org/fr/v1.0.0/) : `<type>(<portée>): <description>`, en français, à l'impératif.
5. Lancez `task lint` et `task test`, et pour le code Rust de la migration `cargo xtask lint` et `cargo xtask test` (voir [docs/DEVELOPMENT.md](./docs/DEVELOPMENT.md)). Pendant la migration vers Rust ([ADR-0011](./docs/adr/0011-migration-rust-skia.md)), la version Go ne reçoit plus de nouvelle fonctionnalité.
6. Vérifiez qu'aucun secret ni aucune donnée personnelle n'est inclus dans vos commits.
7. Mettez à jour [Documentation.md](./Documentation.md) si votre modification change un comportement.
8. Ouvrez la Pull Request en décrivant le changement et la façon de le tester.

## 5. Autres demandes

Toute utilisation non couverte par la licence ou par ce document (usage commercial, redistribution, intégration dans un autre produit) nécessite un accord écrit du titulaire des droits, à demander via une issue.
