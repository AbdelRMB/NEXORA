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

La cloche en haut garde les notifications des 30 derniers jours. *Paramètres › Notifications* choisit, pour chaque type, si elle s’affiche dans la fenêtre, dans Windows ou pas du tout, et quand ne pas vous déranger. NEXORA prévient aussi quand une mise à jour est prête, quand une sauvegarde a échoué et quand le disque est presque plein.

## Statistiques

Elles sont désactivées tant que vous ne les activez pas dans *Statistiques* : commits, temps par projet, langages. Elles sont calculées sur votre ordinateur et y restent.

En bas de la page, *Serveurs locaux* montre les programmes qui écoutent un port, avec leur projet : ouvrez leur adresse, copiez-la ou arrêtez-les.

## GitLab et Bitbucket

Activez *GitLab et Bitbucket* dans la page *Extensions* pour ajouter une page à la barre latérale. Elle montre les merge requests, les issues et les pipelines de vos projets clonés depuis GitLab ou Bitbucket. Elle ne modifie rien.

- Seuls les dépôts GitHub sont trouvés tout seuls : ajoutez les autres avec *Ajouter un dossier*, dans *Projets*.
- Cliquez sur une ligne pour lire sa description et ses commentaires. Un pipeline s’ouvre dans le navigateur.
- Un dépôt public ne demande aucun compte. Pour un dépôt privé, ou un serveur GitLab de votre entreprise, ouvrez *Comptes* et suivez les indications.
- GitLab ne donne les commentaires qu’avec un compte, même ceux d’un dépôt public. Bitbucket ne donne plus accès à ses issues.

## Docker

Activez *Docker* dans la page *Extensions* pour ajouter une page à la barre latérale. Elle montre les conteneurs, rangés par projet Compose, et les images du moteur Docker de cet ordinateur.

- Démarrez, arrêtez ou redémarrez un conteneur, ou tous ceux d’un projet Compose.
- *Journaux* montre les 1 000 dernières lignes écrites par un conteneur.
- Supprimer un conteneur demande une confirmation et garde ses volumes.

Docker doit être installé et démarré. NEXORA ne se connecte jamais à un Docker distant.

## Kubernetes

Activez *Kubernetes* dans la page *Extensions* pour ajouter une page à la barre latérale. Elle montre les pods de vos clusters, ceux qui échouent en premier. Elle ne modifie rien.

- Choisissez un contexte : NEXORA ne contacte aucun cluster avant. *Actualiser* relit ses pods.
- *Journaux* montre les 2 000 dernières lignes de chaque conteneur d’un pod. S’il a redémarré, *Journaux d’avant le dernier redémarrage* aide à comprendre pourquoi.

`kubectl` doit être installé. NEXORA utilise sa configuration, avec vos comptes.

## Bases de données

Activez *Bases de données* dans la page *Extensions* pour ajouter une page à la barre latérale. Elle ouvre un fichier SQLite, ou se connecte à un serveur PostgreSQL, MySQL ou MariaDB.

- Cliquez sur une table pour voir ses 100 premières lignes, ou écrivez une requête puis `Ctrl+Entrée`. Une requête à la fois, 1 000 lignes au plus.
- Une connexion est en lecture seule tant que vous ne cochez pas *Autoriser les requêtes qui modifient les données*. C’est une protection contre les erreurs : pour une base importante, utilisez aussi un compte qui n’a que le droit de lire.
- Le mot de passe est gardé dans le coffre de Windows. Les requêtes écrites sont oubliées quand NEXORA se ferme.
- Pour un serveur hors de votre ordinateur, cochez *Chiffrer la connexion (TLS) et vérifier le certificat du serveur*.
