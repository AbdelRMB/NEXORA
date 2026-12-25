# Projets

## Comment les projets sont trouvés

À chaque démarrage, NEXORA cherche sur vos disques fixes les dépôts Git qui ont un remote GitHub. Il ignore les dossiers de Windows, les caches de paquets et les dossiers lourds comme `node_modules` ou `target`.

- Un autre dossier : *Ajouter un dossier*, ou *Rechercher des projets dans un dossier…* dans la palette (`Ctrl+K`).
- Où chercher, quoi ignorer et à quel rythme : *Paramètres › Projets*. *Ce dossier serait-il ignoré ?* indique la règle qui s’applique à un dossier.
- Un projet dont le dossier a disparu est signalé comme introuvable. Il n’est jamais retiré tout seul : si vous l’avez déplacé, NEXORA propose de le relier à son nouveau dossier, avec ses tâches et ses notes.

## S’y retrouver

La page *Projets* se cherche, se filtre, se trie et se regroupe, en liste ou en cartes. Un jeu de filtres s’enregistre comme une vue. Une étoile épingle un projet dans la barre latérale. Les tags ont un nom et une couleur ; *Paramètres › Projets* permet de les fusionner.

Un clic droit sur un projet, ou le bouton *…*, permet de l’ouvrir dans votre éditeur ou dans l’Explorateur, de l’archiver, de le retirer de NEXORA, de le déplacer dans votre dossier de dépôts ou de l’ouvrir dans sa propre fenêtre.

> [!WARNING]
> *Supprimer de cet ordinateur…* envoie le dossier du projet à la Corbeille, après avoir demandé son nom. Le retirer de NEXORA ne touche pas au dossier ; cochez *Ne plus les détecter* pour qu’il ne revienne pas dans la liste.

## La page d’un projet

| Onglet | Ce qu’il contient |
|---|---|
| Vue d’ensemble | Description, commandes enregistrées, activité récente |
| Fichiers | L’arbre du projet et l’éditeur ([Fichiers](./files.md)) |
| Git | Modifications, historique, branches ([Git](./git.md)) |
| Terminaux | Les terminaux et les commandes enregistrées du projet ([Terminaux](./terminals.md)) |
| Tâches, Notes | Celles de ce projet |
| Dépendances | Les dépendances directes déclarées par ses manifestes. Rien n’est installé. *Vérifier les versions* cherche, avec votre accord, les nouvelles versions et les failles connues |
| Paramètres | Nom, description, variables d’environnement, etc. |

Les deux boutons à côté du chemin le copient, et copient un lien `nexora://` vers le projet, à coller dans une note ou un document de cet ordinateur.
