# Projets

## Comment les projets sont trouvés

À chaque démarrage, NEXORA cherche sur vos disques fixes les dépôts Git qui ont un remote GitHub. Il ignore les dossiers de Windows, les caches de paquets et les dossiers lourds comme `node_modules` ou `target`.

- Un autre dossier : *Ajouter un dossier*, ou *Rechercher des projets dans un dossier…* dans la palette (`Ctrl+K`).
- Où chercher, quoi ignorer et à quel rythme : *Paramètres › Projets*. *Ce dossier serait-il ignoré ?* indique la règle qui s’applique à un dossier.
- Un projet dont le dossier a disparu est signalé comme introuvable. Il n’est jamais retiré tout seul : si vous l’avez déplacé, NEXORA propose de le relier à son nouveau dossier, avec ses tâches et ses notes.

## S’y retrouver

La page *Projets* se cherche, se filtre, se trie et se regroupe, en liste ou en cartes. Un jeu de filtres s’enregistre comme une vue. Une étoile épingle un projet dans la barre latérale. Les tags ont un nom et une couleur ; *Paramètres › Projets* permet de les fusionner.

Un clic droit sur un projet, ou le bouton *…*, permet de l’afficher dans l’Explorateur, de l’archiver, de le retirer de NEXORA, de le déplacer dans votre dossier de dépôts ou de l’ouvrir dans sa propre fenêtre. Pendant un déplacement vers un autre disque, une barre en bas à droite montre l’avancement.

> [!WARNING]
> *Supprimer de cet ordinateur…* envoie le dossier du projet à la Corbeille, après avoir demandé son nom. Le retirer de NEXORA ne touche pas au dossier ; cochez *Ne plus le détecter* pour qu’il ne revienne pas dans la liste. Ses tâches et ses notes restent, sans projet, sauf si vous cochez *Mettre aussi ses tâches et ses notes dans la corbeille*.

## La page d’un projet

Quand vous ouvrez un projet, la barre latérale devient la sienne. En haut de la fenêtre, le nom du projet permet d’en changer, et *Vue globale* revient à toutes les pages. Les terminaux continuent de tourner.

| Onglet | Ce qu’il contient |
|---|---|
| Vue d’ensemble | Description, commandes enregistrées, activité récente |
| Éditeur | L’arbre du projet et l’éditeur ([Fichiers](./files.md)) |
| Git | Modifications, historique, branches ([Git](./git.md)) |
| Terminaux | Les terminaux et les commandes enregistrées du projet ([Terminaux](./terminals.md)) |
| Tâches, Notes | Celles de ce projet |
| Dépendances | Les dépendances directes déclarées par ses manifestes. Rien n’est installé. *Vérifier les versions* cherche, avec votre accord, les nouvelles versions et les failles connues |
| Requêtes | Les requêtes HTTP du projet (voir plus bas) |
| Paramètres | Nom, description, variables d’environnement, etc. |

Les deux boutons à côté du chemin le copient, et copient un lien `nexora://` vers le projet, à coller dans une note ou un document de cet ordinateur.

## Envoyer des requêtes HTTP

L’onglet *Requêtes* d’un projet garde des requêtes à envoyer à une API. Choisissez la méthode, l’adresse, les en-têtes (un par ligne) et le corps, puis *Envoyer*. Ce que vous écrivez est enregistré au fur et à mesure ; la réponse ne l’est pas.

- `{{NOM}}` est remplacé par la variable de ce nom du *Profil* choisi. Les variables se règlent dans l’onglet *Paramètres* du projet.
- Un jeton ou un mot de passe va dans une variable secrète : NEXORA refuse d’enregistrer un en-tête comme `Authorization` écrit en clair.
- *Importer depuis OpenAPI* ajoute les requêtes d’une description OpenAPI ou Swagger, en JSON ou YAML.
- Une redirection est affichée, pas suivie.
