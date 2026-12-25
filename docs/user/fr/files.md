# Fichiers et éditeur de code

## L’arbre

L’onglet *Fichiers* montre les dossiers du projet, avec l’état Git de chaque fichier. Le clic droit permet de créer, renommer, déplacer, copier ou supprimer. Un fichier supprimé va dans la Corbeille. `Ctrl+P` va à un fichier par son nom.

## L’éditeur

Un fichier texte s’ouvre dans l’éditeur. Une image ou un fichier Markdown a un aperçu.

- Plusieurs curseurs (`Alt+clic`, `Ctrl+D`), rechercher et remplacer, blocs repliables, deux volets côte à côte.
- La marge montre les lignes modifiées depuis le dernier commit, et qui a modifié une ligne.
- `.editorconfig` est respecté. *Paramètres › Général* règle la taille du texte, le retour à la ligne et l’enregistrement automatique.
- Un fichier modifié par un autre programme est relu ; si vous l’aviez modifié aussi, NEXORA demande quelle version garder.
- Fermer NEXORA avec des fichiers non enregistrés demande confirmation.

## Problèmes, complétion et navigation

Si un serveur de langage est installé sur l’ordinateur (rust-analyzer, par exemple), NEXORA l’utilise : problèmes, complétion, documentation, définition, références, renommage et mise en forme. Il n’en installe aucun. `Ctrl+Maj+O` va à un symbole du fichier, `Ctrl+T` à un symbole du projet.

## Limites

Un fichier de plus de 20 Mo s’ouvre en lecture seule ; au-delà de 200 Mo, il ne s’ouvre pas. Les serveurs de langage ne servent pas pour les projets placés dans WSL.
