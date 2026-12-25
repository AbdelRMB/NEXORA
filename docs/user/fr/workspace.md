# Recherche, espaces de travail et tableau de bord

## La palette

`Ctrl+K` l’ouvre depuis n’importe où. Tapez quelques lettres pour trouver une commande, un projet, un fichier, une tâche, une note, une branche ou un paramètre. Un préfixe limite la recherche :

| Préfixe | Trouve |
|---|---|
| `>` | Les commandes (`Ctrl+Maj+P`) |
| `p:` | Les projets |
| `f:` | Les fichiers |
| `b:`, `c:` | Les branches et les commits |
| `s:` | Les snippets |

La page *Recherche* (`Ctrl+Maj+F`) montre tous les résultats, avec des filtres par type, projet et date.

## Espaces de travail

Un espace de travail réunit des projets, avec son tableau de bord, ses fenêtres et ses terminaux : un pour le travail et un pour vos projets personnels, par exemple. Changez d’espace avec le bouton en haut à gauche ou `Ctrl+Alt+W`. *Paramètres › Espaces de travail* permet de les ordonner, copier, exporter et supprimer. Supprimer un espace ne supprime aucun projet.

## Tableau de bord

Il est fait de widgets : projets récents, Git, tâches, notes, GitHub, statistiques… *Personnaliser* permet d’en ajouter, de les déplacer et de changer leur taille, et propose des dispositions toutes faites.

## Notifications

La cloche en haut garde les notifications des 30 derniers jours. *Paramètres › Notifications* choisit, pour chaque type, si elle s’affiche dans la fenêtre, dans Windows ou pas du tout, et quand ne pas vous déranger.

## Statistiques

Elles sont désactivées tant que vous ne les activez pas dans *Statistiques* : commits, temps par projet, langages. Elles sont calculées sur votre ordinateur et y restent.

En bas de la page, *Serveurs locaux* montre les programmes qui écoutent un port, avec leur projet : ouvrez leur adresse, copiez-la ou arrêtez-les.

## Docker

Activez *Docker* dans la page *Extensions* pour ajouter une page à la barre latérale. Elle montre les conteneurs, rangés par projet Compose, et les images du moteur Docker de cet ordinateur.

- Démarrez, arrêtez ou redémarrez un conteneur, ou tous ceux d’un projet Compose.
- *Journaux* montre les 1 000 dernières lignes écrites par un conteneur.
- Supprimer un conteneur demande une confirmation et garde ses volumes.

Docker doit être installé et démarré. NEXORA ne se connecte jamais à un Docker distant.
