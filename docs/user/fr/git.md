# Git

NEXORA utilise le Git installé sur votre ordinateur, avec votre configuration, vos hooks et vos identifiants (Git Credential Manager ou agent SSH).

## Faire un commit

1. Ouvrez l’onglet *Git* d’un projet. Les fichiers modifiés sont à gauche ; choisissez-en un pour voir ses différences.
2. Indexez un fichier avec sa case, ou seulement certaines lignes depuis les différences.
3. Écrivez un titre, puis appuyez sur le bouton de commit. *Modifier le dernier commit (amend)* le change au lieu d’en ajouter un. Le brouillon du message est gardé jusqu’au commit.

NEXORA vous avertit d’un fichier très volumineux ou qui semble contenir des identifiants, et d’un commit sur une branche protégée. Avec votre propre clé Gemini (*Paramètres › Git*), le bouton ✨ rédige le message à partir des modifications indexées, qui sont alors envoyées à Google. Rien n’est envoyé sans ce bouton. Dans l’historique, le bouton ✨ d’un commit le résume ; il montre d’abord ce qui sera envoyé.

La vue suit le dépôt : un commit ou un push fait dans un terminal, ou dans un autre programme, s’y voit aussitôt.

## Fetch, pull et push

Les trois boutons sont en haut de l’onglet. Un pull qui demanderait un merge vous le dit d’abord. *Projets › Git* montre tous les dépôts et permet d’en mettre plusieurs à jour d’un coup.

## Branches et historique

- `Ctrl+Maj+B` ouvre les branches : créer, changer, renommer, supprimer, comparer, merge, rebase.
- Un merge, un rebase ou un reset montre ce qu’il fera avant de commencer : commits, fichiers et conflits prévus.
- L’historique se cherche, montre le graphe des branches (toutes ou celles que vous choisissez ; un commit choisi fait ressortir les lignes liées à lui) et propose cherry-pick, revert, tags et reset sur chaque commit.
- *Worktrees et sous-modules* ouvre une branche dans un autre dossier, sans quitter la vôtre, et télécharge les dépôts dont celui-ci a besoin.
- Les stashes mettent vos modifications de côté ; *Abandonner* en garde une copie, pour récupérer une modification abandonnée par erreur.

## Conflits

Quand un merge ou un rebase s’arrête, les fichiers en conflit passent en premier. Pour chacun, gardez votre version, l’autre, les deux, ou modifiez le résultat. Continuez ensuite l’opération, ou annulez-la pour revenir où vous étiez.

## Dépôts dont vous n’êtes pas sûr

La configuration d’un dépôt peut nommer des programmes que Git lance. NEXORA les désactive quand il ne fait que lire un dépôt ou un fetch en arrière-plan. Les commandes que vous demandez (commit, changement de branche, merge…) lancent les hooks du dépôt, comme dans un terminal : regardez un dépôt venu d’un inconnu avant de les utiliser.
