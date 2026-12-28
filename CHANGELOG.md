# Changelog

Toutes les modifications notables de ce projet sont consignées dans ce fichier.

Le format suit [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/) et le projet adhère au [versionnage sémantique](https://semver.org/lang/fr/).

## [Non publié]

## [0.1.0-alpha.27] - 2026-12-28

### Corrigé

- Mise à jour : le téléchargement de la version 0.1.0-alpha.26 pouvait échouer selon la connexion. Cette version reprend le même contenu.

## [0.1.0-alpha.26] - 2026-12-28

### Ajouté

- Éditeur : une page *Éditeur* dans la barre latérale ouvre n’importe quel fichier ou dossier de l’ordinateur, même hors d’un projet. Un fichier d’un projet s’ouvre dans ce projet.
- Windows : NEXORA est proposé dans « Ouvrir avec » pour les fichiers texte et le code, et au clic droit sur un dossier. Vos applications par défaut ne changent pas.

### Modifié

- GitHub : les pages s’affichent tout de suite avec ce qui a été lu la dernière fois, même après un redémarrage, puis se mettent à jour sans rien cacher. Les pages des derniers dépôts utilisés sont lues à l’avance.
- Projets, tableau de bord, tâches, notes, snippets et Git : le contenu est là dès l’ouverture de la page, sans indicateur de chargement.
- Projets : la recherche automatique, au démarrage et de temps en temps, ne s’affiche plus. Seules la toute première recherche et celle demandée avec *Rafraîchir* se montrent.
- GitHub : une panne passagère du réseau laisse affiché ce qui l’était déjà.
- Éditeur : les fichiers et dossiers ignorés par le `.gitignore` sont affichés dans l’arbre, en gris foncé, au lieu d’être masqués. Le menu d’affichage permet toujours de les masquer.

## [0.1.0-alpha.25] - 2026-12-26

### Corrigé

- Mise à jour : la barre des tâches de Windows montre le nouveau logo dès la fin de l’installation, au lieu de garder l’ancien.
- Projets : un gros dépôt déplacé sur un autre disque n’affiche plus Git « Indisponible ». Git relisait tous ses fichiers à chaque fois.

## [0.1.0-alpha.24] - 2026-12-26

### Ajouté

- Projets : pendant le déplacement d’un dossier, une barre de progression en bas à droite montre le projet en cours, la taille déjà copiée et le pourcentage.

### Corrigé

- Git : le worktree du projet est reconnu quand son chemin contient un nom court de Windows (`NOMDUD~1`).

## [0.1.0-alpha.23] - 2026-12-26

### Ajouté

- Extensions : avec un compte sur le site, chacun peut donner de 1 à 5 étoiles à une extension. La moyenne s’affiche sur le site et dans la page *Extensions*.
- Notifications : NEXORA prévient quand une mise à jour est prête, quand une sauvegarde automatique échoue et quand le disque de ses données est presque plein. Réglage dans *Paramètres › Notifications*.
- Projets : au retrait d’un projet, une case envoie aussi ses tâches et ses notes dans la corbeille. Sinon, elles restent, sans projet.
- Recherche des projets : les disques montés dans un dossier, sans lettre, sont reconnus.
- Paquet pour le Microsoft Store, prêt mais pas encore publié. Cette copie est mise à jour par le Store et garde ses propres données.
- Paquet MSI pour installer NEXORA sur les ordinateurs d’une entreprise.
- Nouveau logo : un N en ruban plié, traversé par quatre lignes de couleur, comme les câbles du site.

### Corrigé

- GitHub : la connexion ne s’arrête plus au bout de 8 heures. NEXORA la renouvelle seul ; il faut se reconnecter une dernière fois.
- Notifications : celles des extensions installées sont maintenant gardées dans le centre de notifications.
- Git : un dépôt distant supprimé, renommé ou inaccessible à votre compte est annoncé comme tel, et non plus comme une panne de réseau.
- Lecteurs d’écran : plusieurs textes simples (tableau de bord, corbeille des tâches, détail d’une extension…) n’étaient pas lus.

## [0.1.0-alpha.22] - 2026-12-25

### Ajouté

- Extensions : chacun peut créer un compte sur le site, y fabriquer son fichier signé et le proposer au catalogue. L’administrateur accepte ou refuse ; une extension acceptée apparaît dans la page *Extensions* quelques minutes plus tard.

## [0.1.0-alpha.21] - 2026-12-25

### Ajouté

- Mode projet : ouvrir un projet donne à la barre latérale ses propres onglets (éditeur, Git, terminaux…). La barre du haut permet de changer de projet et de revenir à la vue globale, sans arrêter les terminaux.
- Extensions : la page ressemble à celle d’un éditeur de code, avec recherche, extensions installées et à installer, et détail de chacune. Un catalogue signé propose des extensions à installer d’un clic.

### Modifié

- Git : ce qui est fait dans un terminal ou un autre programme (stage, commit, push, branche) apparaît aussitôt, sans changer d’onglet.
- Terminaux : défilement au pixel, et une sortie continue n’occupe plus toute l’application.
- Terminaux : ouvrir une page de terminaux permet de taper aussitôt.
- Fermer la fenêtre avec des terminaux ouverts demande toujours une confirmation.

### Supprimé

- Ouverture dans un éditeur externe, et ses réglages : les fichiers s’ouvrent dans l’éditeur de NEXORA.

### Corrigé

- GitHub : un refus passager de GitHub ne déconnecte plus le compte.

## [0.1.0-alpha.20] - 2026-12-25

### Ajouté

- Notifications : une cloche dans la barre du haut, avec le nombre de non lues, ouvre le centre de notifications. Il garde les 30 derniers jours, classés par jour, se filtre par catégorie ou sur les non lues ; une notification se marque lue, se retire, ou ouvre ce dont elle parle.
- Notifications : NEXORA prévient aussi par une notification Windows quand une autre application est au premier plan. Un clic ramène la fenêtre au bon endroit.
- Paramètres : section *Notifications*. Pour Git, GitHub, les terminaux, les tâches et la recherche de projets, choisissez : dans la fenêtre, dans le centre, par Windows, avec un son, ou rien du tout.
- Notifications : *Ne pas déranger*, à la main ou chaque jour entre deux heures. Les notifications restent dans le centre ; les erreurs peuvent passer quand même.
- Tableau de bord : trois nouveaux widgets, *Tâches à faire* (en retard, du jour et en cours, avec ajout rapide), *Notifications* et *Notes épinglées*.
- Palette (`Ctrl+K`) : elle trouve aussi les fichiers (`f:`), les branches (`b:`) du projet affiché et des favoris, les commits (`c:`) du projet affiché et le dernier de chaque projet, et les paramètres (`@`). Ces préfixes étaient annoncés comme indisponibles.
- Palette : `Ctrl+Maj+P` l’ouvre directement sur les commandes.
- Palette : les dernières recherches sont proposées à l’ouverture. *Paramètres › Confidentialité* permet de ne plus les garder ou de les effacer.
- Snippets : une variable écrite `${1:nom}` est demandée avant la copie, avec l’aperçu du résultat.
- Snippets : `Ctrl+Alt+S` crée un snippet depuis le texte sélectionné dans un fichier ou un terminal.
- Notes : exporter une note, un dossier ou toutes les notes en fichiers Markdown, et importer des fichiers ou un dossier `.md`.
- Terminal : exporter le contenu d’un terminal en texte ou en page HTML avec ses couleurs (menu de l’onglet).
- Paramètres › Stockage : place occupée, sauvegardes (auparavant dans *Général*), compactage de la base, cache GitHub, réinitialisation de NEXORA.
- Paramètres › Confidentialité : supprimer d’un coup la connexion GitHub, la clé Gemini et les variables secrètes, par exemple avant de désinstaller.
- Paramètres › Avancé : fichier de diagnostic à joindre au signalement d’un problème, sans secret.
- GitHub : effacer les données en cache d’un dépôt depuis son menu.
- Tableau de bord : une galerie montre les widgets disponibles, à ajouter d’un clic ou à glisser à leur place.
- Tableau de bord : dispositions toutes faites « Focus code », « Revue GitHub » et « Gestion de projet », avec retour en arrière.
- Tableau de bord : widget « Activité GitHub » (workflows en échec, pull requests à relire et les vôtres).
- GitHub : onglet « Mes pull requests », avec celles à relire, créées par vous ou assignées, sur tous vos dépôts.
- Notifications : export dans un fichier CSV, selon les filtres affichés.
- Environnements : gestionnaires de versions trouvés (nvm-windows, fnm, Volta, pyenv-win, rustup) et versions qu’ils contiennent.
- Environnements : variables système affichées à la demande, celles qui ressemblent à des secrets restant masquées.
- Projets : onglet « Dépendances », qui montre les dépendances directes déclarées dans les manifestes, sans rien installer.
- Projets : un dépôt déplacé à la main est reconnu ; NEXORA propose de relier le projet à son nouveau dossier, avec ses tâches, ses notes et ses terminaux.
- Recherche : page « Recherche » (`Ctrl+Shift+F`) avec filtres par type, projet et période ; la palette trouve aussi les pull requests et issues déjà lues, et les outils installés.
- Tâches : liens vers des notes, des commits, des issues et des pull requests ; créer une tâche depuis le menu d'un commit ou d'une issue.
- Notes : `[[task:…]]`, `[[project:…]]` et `[[commit:…]]` ouvrent une tâche, un projet ou un commit ; les tâches liées s'affichent sous la note.
- Paramètres › Espaces de travail : les voir tous avec leur nombre de projets, les activer, renommer, ordonner, dupliquer ou supprimer.
- Espaces de travail : exporter un espace dans un fichier et l’importer sur un autre ordinateur. Les projets sont retrouvés par leur dossier ou leur dépôt distant ; les variables des profils de terminal ne sont jamais exportées.
- Tableau de bord : des raccourcis vers une note ou une adresse web. Dupliquer un espace de travail copie aussi son tableau de bord et ses raccourcis.
- GitHub : onglet « Commits » du dépôt, qui réunit l’historique de l’ordinateur et celui de GitHub : commits non poussés, non récupérés, et l’endroit où les deux se séparent. Un clic montre le message, la signature vérifiée et les modifications.
- GitHub : comparer deux branches ou tags, avec leurs commits et leurs fichiers.
- GitHub : créer, modifier et supprimer les labels et les jalons d’un dépôt, avec l’échéance et la progression des jalons.
- GitHub : créer une branche depuis une issue ; la pull request ouverte depuis cette branche fermera l’issue.
- GitHub : les propriétaires du code (`CODEOWNERS`) et les relecteurs proposés par GitHub apparaissent en premier dans le choix des relecteurs.
- GitHub : mettre à jour la branche d’une pull request par rebase.
- GitHub : réagir aux descriptions, aux commentaires et aux reviews, et voir les réactions des autres.
- GitHub : en écrivant, `@` propose les personnes et `#` les issues et pull requests ; le Markdown est coloré, avec les raccourcis de l’éditeur des notes.
- GitHub : une issue ou une pull request montre celles qui la citent, et celle qui la fermera.
- GitHub : administrer un dépôt depuis le menu « Dépôt » : nom, description, site, topics, visibilité, branche par défaut, fonctionnalités et façons de fusionner. Après un renommage, les dossiers de l’ordinateur suivent.
- GitHub : archiver, transférer ou supprimer un dépôt, après confirmation.
- GitHub : donner une étoile à un dépôt et choisir ses notifications depuis l’onglet « Code » ; onglet « Étoiles » pour retrouver, filtrer, classer et cloner les dépôts étoilés.
- GitHub : voir qui a accès à un dépôt, inviter quelqu’un, changer son rôle ou retirer son accès, et gérer les équipes d’une organisation.
- GitHub : protéger les branches d’un dépôt : rulesets créés, modifiés ou supprimés dans NEXORA, et protection classique affichée.
- GitHub : webhooks, clés de déploiement et site GitHub Pages d’un dépôt, gérés dans son administration.
- GitHub Actions : télécharger ou supprimer les artefacts d’une exécution, et gérer les caches, les secrets, les variables et les environnements d’un dépôt depuis son administration.
- GitHub Actions : créer et modifier les fichiers de workflow dans l’éditeur, qui signale les erreurs avant le push.
- GitHub : lire, créer, modifier, étoiler, cloner et supprimer des gists, ou les enregistrer comme snippets.
- GitHub : voir et modifier son profil, son statut, ses adresses e-mail et ses clés SSH et GPG depuis l’onglet *Compte*.
- GitHub : onglet *Explorer* pour chercher des dépôts, du code, des issues, des PR et des comptes, consulter n’importe quel dépôt ou profil, gérer ses organisations et retrouver ses dépôts pas encore clonés.
- GitHub : voir et fermer les alertes de sécurité d’un dépôt, consulter ses statistiques (commits, contributeurs, visites, clones) et gérer ses paquets.
- GitHub : lire, lancer et commenter les discussions d’un dépôt, et retenir la réponse à une question.
- GitHub Projects : voir ses projets en tableau ou en liste, déplacer les cartes, modifier leurs champs, ajouter une issue, une PR ou un brouillon.
- GitHub : les listes et les détails affichés se mettent à jour tout seuls ; une notification annonce les revues, commentaires et checks de vos pull requests.
- Git : la signature des commits (GPG, SSH ou X.509) est signalée avant de commiter, avec un avertissement s’il manque la clé.
- GitHub : plusieurs comptes connectés à la fois, avec un compte principal et un compte au choix par propriétaire ou par dépôt.
- Fichiers : voir qui a modifié chaque ligne (*blame*), depuis l’aperçu ou le menu d’un fichier. Un clic ouvre le commit dans l’onglet *Git*.
- Recherche des projets : les distributions WSL peuvent être incluses (*Paramètres › Projets*). Seuls leurs dossiers personnels sont parcourus.
- Éditeur : plan du fichier (fonctions, types, titres…) à côté du texte, et `Ctrl+Maj+O` pour aller à un symbole. Rust, TypeScript, JavaScript, Python, Go, C, C++, C#, Java, CSS, Markdown, JSON, YAML, TOML, SQL, Bash et PowerShell.
- Éditeur : indentation par défaut (espaces ou tabulations, taille), nettoyage à l’enregistrement (espaces en fin de ligne, saut de ligne final) ; la police et la taille de l’éditeur valent aussi pour les snippets et l’édition sur GitHub, la taille pour les notes.
- Éditeur : deux fichiers à la fois, côte à côte ou l’un au-dessus de l’autre (`Ctrl+\`), avec des onglets à glisser d’un volet à l’autre.
- Paramètres : raccourcis clavier modifiables, avec recherche, touches partagées signalées, réinitialisation, export et import.
- Terminal : intégration du shell, expérimentale et désactivée par défaut (*Paramètres › Terminal*). Chaque commande est marquée réussie ou échouée, `Ctrl+Maj+Haut` et `Ctrl+Maj+Bas` passent de l’une à l’autre, un menu les liste, et les nouveaux volets s’ouvrent dans le dossier courant.
- Notifications : avec cette intégration, une commande de plus de 30 secondes qui se termine sans que vous la regardiez est annoncée.
- Fenêtres : ouvrir un projet dans sa propre fenêtre (menu du projet), ou y déplacer un onglet de terminal (menu de l’onglet), par exemple sur un second écran. Fermer cette fenêtre ne coupe rien : le terminal revient dans la fenêtre principale.
- Paramètres › Avancé : exporter vos paramètres dans un fichier et les importer sur un autre ordinateur, avec l’aperçu et le choix de ce qui change. Les chemins et les secrets n’en font pas partie.
- Paramètres : réinitialiser une section, ou tous les paramètres.
- Snippets et gists : le code s’écrit dans le même éditeur que les fichiers (plusieurs curseurs, recherche, repli, commentaires).
- Lecteurs d’écran : le texte des champs et de l’éditeur se lit par caractère, mot et ligne, et suit le curseur.
- Éditeur : après la ligne du curseur, qui l’a modifiée en dernier, quand et dans quel commit (`Ctrl`+clic pour l’ouvrir).
- Éditeur : minicarte du fichier et ligatures, au choix dans *Paramètres › Général*.
- Éditeur : les serveurs de langage installés (rust-analyzer, TypeScript, Pyright, gopls, clangd, C#) vérifient le code pendant la frappe. Les problèmes sont soulignés et listés pour tout le projet (`Ctrl+Maj+M`). NEXORA demande votre accord pour chaque projet avant de lancer un serveur.
- Éditeur : avec un serveur de langage, complétion pendant la frappe, explication au survol, paramètres des appels, définition (`F12`), références (`Maj+F12`), renommage avec aperçu (`F2`), corrections (`Ctrl+.`) et mise en forme (`Maj+Alt+F`, ou à l’enregistrement en option).
- Éditeur : un clic droit dans le texte ouvre un menu (couper, copier, coller et les fonctions du langage).
- Palette : `Ctrl+T` cherche un symbole dans tout le projet, avec un serveur de langage (préfixe `#`).
- Éditeur : types et noms des paramètres indiqués dans le texte, en option.
- Page *Statistiques* : projets, langages, vos commits par jour avec un calendrier de l’année, tâches terminées et terminaux, sur 7 jours, 30 jours ou un an, avec export CSV. Tout est calculé sur votre ordinateur.
- Temps passé par projet, désactivé par défaut (Paramètres › Confidentialité).
- Processeur et mémoire utilisés par NEXORA et ses terminaux, dans la barre de statut.
- Tableau de bord : widgets des commits de la semaine, des langages et des projets actifs.
- Page *Extensions* : désactivez GitHub, Tâches, Notes, Snippets, Environnements ou Statistiques si vous ne les utilisez pas. Leurs pages, commandes et widgets disparaissent, vos données restent.
- Liens `nexora://` : ouvrir un projet ou une page de NEXORA depuis une note, un document ou un navigateur. Un bouton à côté du chemin d’un projet copie son lien.
- Installateur : choix du raccourci sur le bureau et des liens vers NEXORA.
- Désinstallation : une case permet de supprimer aussi vos données et vos connexions. Sans elle, tout est conservé.
- Guide utilisateur complet, en français et en anglais (`docs/user`).
- Snippets : importer les fichiers de vos GitHub Gists.
- Version portable : une archive qui garde ses données à côté du programme.
- Git : worktrees (ouvrir une branche dans un autre dossier) et sous-modules (télécharger, mettre à jour).
- Dépendances d’un projet : chercher les nouvelles versions et les failles connues, avec votre accord.
- GitHub : lire et modifier le wiki d’un dépôt.
- Statistiques : les serveurs locaux (ports écoutés), leur projet, et de quoi les ouvrir ou les arrêter.
- Historique Git : graphe des branches que vous choisissez, ligne principale seule, et mise en avant des lignes liées au commit choisi.
- Bouton ✨ sur un commit (résumé) et dans un terminal (explication d'une erreur), avec votre clé Gemini : le texte est montré avant d'être envoyé.
- GitHub Enterprise : choisissez le serveur de votre entreprise dans *Paramètres › GitHub*. Un serveur à la fois ; en changer déconnecte les comptes.
- Projets : onglet *Requêtes*, pour garder et envoyer des requêtes HTTP avec les variables du projet, et importer une description OpenAPI ou Swagger.
- Docker : une page à activer dans *Extensions* montre les conteneurs, par projet Compose, leurs journaux et les images, et permet de les démarrer, de les arrêter ou de les supprimer.
- Bases de données : une page à activer dans *Extensions* ouvre des bases SQLite, PostgreSQL, MySQL et MariaDB, montre leurs tables et exécute des requêtes. En lecture seule tant que vous n'autorisez pas les changements.
- Extensions : installer une extension depuis un fichier signé `.dwx`. Elle s'exécute isolée et n'obtient que les autorisations acceptées ; ses pages et ses commandes s'ajoutent à NEXORA. Un SDK et un exemple sont dans `sdk/`.
- Kubernetes : page en lecture seule, à activer dans *Extensions*. Pods de vos contextes, ceux qui échouent en premier, et leurs journaux.
- GitLab et Bitbucket : page en lecture seule, à activer dans *Extensions*. Merge requests, issues et pipelines de vos projets, avec descriptions et commentaires ; serveurs GitLab d'entreprise compris.
- - Synchronisation : gardez les mêmes tâches, notes, snippets et paramètres sur vos ordinateurs, par un dossier que vous partagez déjà (OneDrive, lecteur réseau). Tout y est chiffré avec une clé que seuls vos ordinateurs ont (*Paramètres › Synchronisation*).
- - Équipes : partagez des notes, des snippets et des espaces de travail choisis, par un dossier chiffré commun.

### Corrigé

- L’activité des projets expirée est maintenant supprimée de la base ; elle y restait pour toujours.
- Tableau de bord : deux widgets qui remplissent une ligne restent côte à côte quelle que soit la largeur de la fenêtre.
- Raccourcis clavier : ils continuent de marcher quand l'élément actif disparaît, par exemple après l'ouverture d'un résultat ; `Alt+←` et `Alt+→` marchent aussi dans un champ de texte.
- L’infobulle d’un bouton ne recouvre plus le menu qu’il vient d’ouvrir.
- Supprimer un espace de travail qui n’est pas actif ne change plus la disposition de la fenêtre.
- Dialogues : la touche Tab atteint tous les éléments, y compris les cases à cocher et les listes.
- GitHub : les listes d’issues, de pull requests, d’exécutions et de releases s’utilisent au clavier et avec un lecteur d’écran.
- Une infobulle ne recouvre plus un dialogue qui vient de s’ouvrir.
- Les emojis s’affichent en couleur.
- Installateur en français : les accents s’affichent correctement.
- Mémoire : changer souvent de page n’en consomme plus un peu à chaque fois.
- Page Projets : l’état Git des projets affichés est lu tout de suite, sans devoir ouvrir ou rafraîchir chaque projet.
- Tableau de bord : les terminaux actifs affichent leur nom.
- Onglet Fichiers : le champ de recherche n’est plus écrasé par les boutons.
- L'historique d'une branche qui porte le nom d'un fichier se lit.
- *Ajouter un dossier* ajoute vraiment le dossier choisi : un dépôt sans remote GitHub était ignoré, malgré le message de réussite.

### Modifié

- GitHub : la vérification de tous les dépôts demande beaucoup moins de requêtes.
- Recherche des projets : les recherches automatiques vont plus vite, sans relire les dossiers vides de projets qui n’ont pas changé. *Actualiser* relit toujours tout.
- Disque plein : le message le dit clairement, au lieu d’une erreur inattendue, et rappelle que rien n’a été écrit.
- Fichiers : passer d’un projet à l’autre toute la journée n’occupe plus toujours plus de mémoire ; les fichiers des huit derniers projets restent ouverts, les autres sont relus du disque.

### Sécurité

- Git : un dépôt récupéré ailleurs ne peut plus lancer un programme quand NEXORA lit son état ou télécharge ses commits en arrière-plan.
- Un nom qui cache sa vraie fin par des caractères invisibles est affiché tel qu’il est.
- L’application ne contient plus les chemins des dossiers de l’ordinateur qui l’a compilée.

## [0.1.0-alpha.19] - 2026-12-23

### Ajouté

- Fichiers : double-cliquer dans le vide de la liste crée un fichier, à nommer avec son extension. `src/app.js` crée aussi le dossier.
- Fichiers : clic droit dans le vide de la liste pour créer un fichier ou un dossier, coller, ouvrir un terminal, afficher dans l’Explorateur, rechercher, copier le chemin et régler l’affichage.
- Fichiers : le menu d’un fichier ou d’un dossier permet aussi de couper, copier, coller, créer à côté, ouvrir un terminal, exécuter un script et rechercher dans un dossier.
- Fichiers : raccourcis de la liste, `F2` (renommer), `Suppr` (corbeille), `Ctrl+C`, `Ctrl+X` et `Ctrl+V`. Les fichiers copiés dans l’Explorateur de Windows se collent aussi.
- Fichiers : glisser un fichier ou un dossier vers un autre dossier le déplace, après confirmation ; ceux glissés depuis l’Explorateur sont copiés.

### Corrigé

- Terminal : après un redémarrage de NEXORA pendant que Claude Code tournait, la molette ne faisait plus rien dans le terminal restauré.
- Terminal : Claude Code reste en plein écran même après un lancement interrompu : la molette parcourt la conversation, la saisie et les infos du bas ne bougent pas. Une variable `CLAUDE_CODE_NO_FLICKER` ou `CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN` déjà définie est respectée.

## [0.1.0-alpha.18] - 2026-12-23

### Ajouté

- GitHub : onglet *Notifications*. La boîte de réception se filtre par dépôt, par raison et sur les non lues ; une notification se marque lue ou terminée, on peut s’en désabonner, et elle s’ouvre dans NEXORA quand son dépôt est sur cet ordinateur.
- GitHub : onglet *Code* du dépôt courant, sans rien cloner ni récupérer. Il parcourt une branche, un tag ou un commit, cherche un fichier, affiche le code coloré, le Markdown et les images, l’auteur de chaque ligne (*blame*) et l’historique, et télécharge un fichier.
- GitHub : page d’accueil du dépôt dans l’onglet *Code* : description, topics, étoiles, forks, abonnés, licence, langages, dernières releases, contributeurs et README.
- GitHub : dans l’onglet *Code*, modifier, créer, renommer ou supprimer un fichier directement sur GitHub, sans clone. Le commit se fait sur la branche affichée ou sur une nouvelle, avec une pull request. Si quelqu’un a modifié la branche entre-temps, rien n’est écrasé.
- Nouveau dépôt : création directement sur GitHub, vide, avec README, `.gitignore` et licence, ou depuis un dépôt modèle, puis clonage si vous le voulez.
- Terminal : quand un terminal est divisé, une liste à droite montre ses volets. Un clic y mène, et sa croix ferme ce volet sans fermer les autres.

### Corrigé

- Terminal : la molette fait défiler la conversation de Claude Code et l’historique des autres programmes plein écran qui la gèrent ; elle ne faisait rien. `Maj+Page préc.` et `Maj+Page suiv.` leur parviennent aussi.
- Terminal : `Maj+Entrée` va à la ligne dans Claude Code et PowerShell au lieu d’envoyer.
- GitHub : ouverte avant la fin de la recherche des projets, la page restait sur « aucun dépôt Git », et l’onglet *Dépôts* pouvait rester vide ; les dépôts s’affichent maintenant dès qu’ils sont trouvés.
- Accessibilité : les onglets du dépôt courant (Modifications, Historique, Code…) et les commits de l’historique sont annoncés par les lecteurs d’écran, et ces onglets s’atteignent au clavier.

## [0.1.0-alpha.17] - 2026-12-22

### Ajouté

- Releases : liste, notes, création et modification (notes générées par GitHub), envoi et suppression de fichiers, suppression d'une release.
- Issues : verrouiller, épingler, transférer, supprimer, sous-issues et types d'issue, chacun après confirmation.
- Revue de code des pull requests : commentaires sur une ligne ou une plage, suggestions de code, réponses et résolution des fils, fichiers marqués vus ; la revue en cours est gardée localement puis envoyée en commentaire, approbation ou demande de changements.
- Pull requests : fusion selon les méthodes du dépôt avec message modifiable, suppression de la branche, fusion automatique une fois les checks passés et file de fusion ; raisons du blocage affichées (brouillon, conflits, branche en retard, règles), mise à jour de la branche et relance d'un check.
- Coloration syntaxique par tree-sitter pour Rust, JavaScript, TypeScript, JSON, Python, Go, C, C++, C#, Java, HTML, CSS, Markdown, YAML, TOML, SQL, Bash et PowerShell : plus juste, calculée en arrière-plan à partir de l'analyse précédente, aux couleurs du thème clair ou sombre.
- Éditeur : repliement des blocs par leur indentation (flèches dans la marge, `Ctrl+Maj+[` et `Ctrl+Maj+]`, `Ctrl+Alt+[` et `Ctrl+Alt+]` pour tout replier ou tout déplier) et retour à la ligne des lignes trop longues (réglage *Retour à la ligne*, `Alt+Z`).
- Recherche plein texte : la palette (`Ctrl+K`) trouve les tâches et les notes par leur titre, leur texte ou leurs tags, accents ignorés et mots commencés (`t:` et `n:` pour s'y limiter) ; l'index se tient à jour seul et peut être reconstruit depuis la palette.
- Workspaces : le sélecteur de la barre du haut (`Ctrl+Alt+W`) crée, renomme, duplique et supprime des workspaces. Chacun garde sa disposition (barre latérale, panneaux, page ouverte), et la liste des projets, les tâches, les notes et le dashboard ne montrent que ses projets, avec un bouton « Voir tout ». On y ajoute des projets depuis leur menu dans la liste. Supprimer un workspace ne supprime aucun projet, tâche ni note. Des règles automatiques (tag, langage, propriétaire GitHub, dossier) y ajoutent des projets ; la palette trouve les workspaces ; le dashboard et la liste des terminaux suivent le workspace actif, et un réglage permet de fermer les terminaux des autres workspaces à la bascule (rouverts au retour).
- Environnements : la page *Environnements* liste les outils de développement trouvés (Node, Python, Go, Rust, Java, .NET, Docker, Git, WSL…) avec leur version, toutes leurs installations, et un lien pour installer ceux qui manquent ; NEXORA n'installe rien. Les alias vides du Microsoft Store sont signalés, et les dossiers du `PATH` en double ou introuvables aussi.
- Vue projet : la carte « Environnement » compare les versions attendues (`.nvmrc`, `package.json`, `go.mod`, `rust-toolchain`, `pyproject.toml`, `.tool-versions`, `global.json`…) aux outils installés et avertit en cas d'écart.
- Vue projet › Settings : variables d'environnement par profil, valeurs secrètes dans le coffre de Windows, import d'un fichier `.env` ; elles sont données aux terminaux et aux commandes du projet.
- Fichiers : les fichiers s’ouvrent dans des onglets. Un fichier choisi s’ouvre en italique et le suivant le remplace ; il reste dès qu’il est modifié ou double-cliqué. Un point signale les modifications non enregistrées, fermer un tel onglet demande une confirmation. `Ctrl+W` ferme l’onglet, `Ctrl+Tab` passe au suivant, les onglets se déplacent à la souris.
- Fichiers : changer d’onglet dans un projet (Git, Terminaux…) ne perd plus les fichiers ouverts ni ce qui y a été tapé.
- Fichiers : `Ctrl+Maj+S` ou le bouton au bout des onglets enregistre tous les fichiers modifiés.
- Fichiers : les fichiers ouverts, avec leur curseur, se rouvrent au lancement suivant. Ce qui n’était pas enregistré est gardé en lieu sûr pendant la frappe et revient tel quel, même après un arrêt brutal de NEXORA ou de Windows, sans toucher au fichier tant que vous n’enregistrez pas.
- Paramètres : enregistrement automatique des fichiers, après une pause de frappe (durée réglable) ou quand l’éditeur perd le focus. Un fichier modifié ailleurs n’est jamais écrasé.
- Fichiers : quand un fichier a changé sur le disque pendant que vous le modifiiez, « Comparer » montre côte à côte la version du disque et la vôtre avant de choisir.
- Fichiers : un clic sur une marque Git de la marge montre les lignes du dernier commit. On peut annuler ce bloc (`Ctrl+Z` le rend) ou l’indexer seul, sans le reste du fichier.
- Git : dans un conflit, « Ouvrir dans l’éditeur » ouvre le fichier dans NEXORA quand c’est l’éditeur choisi, ou qu’aucun autre n’est installé.
- Fichiers : le bouton « Lancer » exécute le fichier affiché (Python, Node, PowerShell, batch…) ou une commande du projet dans un terminal de NEXORA, après votre accord.
- Paramètres : police, taille du texte et hauteur de ligne de l’éditeur de fichiers, appliquées sans redémarrer.
- Fichiers : recherche dans le contenu du projet (`Ctrl+Maj+F` ou le bouton à côté de la recherche) : casse, mot entier, expression régulière, fichiers à inclure ou exclure. Les lignes trouvées s’affichent au fur et à mesure et s’ouvrent à leur place. Les fichiers ignorés par Git, binaires ou trop gros sont laissés de côté.
- Fichiers : remplacement dans tout le projet (`Ctrl+Maj+H`). Chaque ligne montre l’ancien texte barré et le nouveau, les groupes `$1` des expressions sont repris, et une confirmation liste les fichiers avant de les écrire. Leur encodage est gardé ; les fichiers ouverts avec des modifications non enregistrées sont laissés de côté.
- Éditeur : la sélection se déplace à la souris par glisser-déposer ; avec `Ctrl`, elle est copiée. `Ctrl+Z` annule le déplacement d’un coup.
- Fichiers : les conflits de fusion se résolvent dans l’éditeur. Un bandeau compte les blocs `<<<<<<<`, garde votre version, la leur ou les deux (`Ctrl+Z` revient en arrière), passe au suivant, puis marque le fichier résolu une fois enregistré.
- Éditeur : guides d’indentation (activés par défaut) et espaces visibles en option, dans Paramètres › Général.
- Éditeur : les paires de crochets sont colorées selon leur profondeur, en ignorant ceux des chaînes et des commentaires.
- Git : « Ouvrir dans NEXORA » dans le menu d’un fichier modifié l’ouvre dans l’onglet Fichiers.
- Paramètres : l’éditeur « NEXORA (éditeur intégré) » ouvre dans NEXORA les fichiers cliqués dans un terminal, à leur ligne et colonne. Sans éditeur installé, ils s’y ouvrent aussi.
- Fichiers : créer un fichier ou un dossier (boutons de la barre de l’arbre ou menu d’un dossier), renommer, dupliquer et mettre à la corbeille de Windows depuis le menu d’un fichier ou d’un dossier. Les noms refusés par Windows sont signalés pendant la saisie, rien n’est jamais écrasé, la corbeille demande une confirmation, et le fichier affiché comme les favoris suivent un renommage.

### Corrigé
- Fichiers : ce qui est tapé pendant l’enregistrement d’un fichier n’est plus marqué comme enregistré.
- Fichiers : un fichier vide, comme un fichier tout juste créé, s’ouvre dans l’éditeur au lieu d’afficher « Ce fichier est vide ».
- Fichiers : ouvrir un document Markdown dont un lien est en gras (ou du code en italique) ne fait plus planter NEXORA.

## [0.1.0-alpha.16] - 2026-12-22

### Corrigé

- Terminal : la molette fait défiler la sortie du terminal et ne rappelle plus les commandes déjà envoyées, qui restent sur les flèches du clavier.

## [0.1.0-alpha.15] - 2026-12-21

### Ajouté

- Fichiers : un fichier texte s’ouvre dans un éditeur et se modifie sur place. Coloration, numéros de ligne, curseurs multiples (`Ctrl+D`, `Alt`+clic), commenter, déplacer ou dupliquer des lignes, rechercher et remplacer (`Ctrl+F`, `Ctrl+H`, expressions régulières), aller à une ligne (`Ctrl+G`). `Ctrl+S` enregistre en gardant l’encodage et les fins de ligne du fichier, et suit le `.editorconfig` du projet. La marge montre les lignes modifiées depuis le dernier commit. Si le fichier change sur le disque pendant la modification, vous choisissez quelle version garder ; changer de fichier ou quitter NEXORA avec des modifications non enregistrées demande une confirmation.

### Corrigé

- Les tailles en anglais s’écrivent au pluriel (« 512 bytes »).

## [0.1.0-alpha.14] - 2026-12-21

### Ajouté

- Notes : page « Notes » et onglet du même nom dans chaque projet. Dossiers, étiquettes, favoris, notes épinglées, recherche et corbeille de 30 jours. L’éditeur colore le Markdown et s’enregistre tout seul ; l’aperçu s’affiche seul ou à côté du texte, avec des cases à cocher cliquables.
- Notes : `[[Titre]]` mène à une autre note, créée si elle n’existe pas ; chaque note montre celles qui la citent.
- Notes : nouvelle note partout avec Ctrl+Alt+N, et « Note du jour » dans la palette.
- Notes : les titres sont proposés après `[[`.
- Notes : l’historique d’une note montre ce qui a changé depuis chaque version et permet d’y revenir.
- Snippets : page « Snippets » pour garder des extraits de code. Langage deviné tout seul, coloration, catégories, étiquettes, favoris, projet, recherche dans tout le contenu, tri par date, par nombre de copies ou par nom. Un bouton copie le code depuis la liste.
- Fichiers : l'onglet « Fichiers » d'un projet montre son arborescence avec l'état Git de chaque fichier. Aperçu du code en couleurs, des documents Markdown et des images ; recherche d'un fichier avec `Ctrl+P` et dans un fichier avec `Ctrl+F` ; fichiers favoris ; ouverture dans l'éditeur, avec l'application par défaut ou dans l'Explorateur ; accès direct aux modifications et à l'historique d'un fichier. Rien n'est modifié dans le projet, et un script n'est jamais lancé sans confirmation.
- Snippets : `s:` dans la palette retrouve un snippet, Entrée le copie, Ctrl+Entrée l’affiche.
- Snippets : export et import dans un fichier JSON, avec un résumé avant d’importer et le choix de garder, remplacer ou doubler ceux qui existent déjà.

### Modifié

- Projets : les notes courtes d’un projet deviennent une note épinglée de ce projet ; le champ disparaît de ses paramètres.

### Corrigé

- Projets : dans « Dépôts Git », le nom et le chemin des dépôts ne sont plus coupés.
- Menus : ouvert au clavier, un menu apparaît sous son bouton et non plus près de la souris.
- Arbres : un nom trop long se termine par des points de suspension.

### Supprimé

- Installateur : la reprise d’une installation antérieure à la 0.1.0 (dossier retrouvé par son désinstallateur, ancien cache). Les versions 0.1.0 et suivantes se mettent toujours à jour en place.

## [0.1.0-alpha.13] - 2026-12-21

### Ajouté

- GitHub Actions : lancer un workflow à la main sur une branche, avec ses entrées ; l’activer ou le désactiver ; annuler une exécution en cours.
- GitHub Actions : l’état de la branche courante est visible dans la liste des projets et la page des dépôts.
- Tâches : page « Tâches » et onglet du même nom dans chaque projet. Liste groupée (statut, projet, priorité, échéance), triée et filtrée, vues enregistrées, sélection multiple ; statut, priorité et échéance se changent depuis la liste. Un panneau montre une tâche : description Markdown, dates, répétition, étiquettes, sous-tâches et historique. Les tâches supprimées restent 30 jours dans la corbeille.
- Tâches : tableau Kanban (une colonne par statut, cartes glissées d’une colonne à l’autre ou réordonnées, limite de tâches au choix par colonne) et calendrier par mois ou par semaine (glisser une tâche change son échéance ; les tâches sans échéance sont sur le côté).
- Tâches : notification quand une tâche est à finir aujourd’hui ou demain, ou en retard, avec un bouton pour l’ouvrir.
- Tâches : création rapide partout avec Ctrl+Maj+N, sur une seule ligne (`!haute #étiquette @projet demain`).

## [0.1.0-alpha.12] - 2026-12-21

### Corrigé

- Terminal : la molette fait défiler la sortie du terminal et ne rappelle plus les commandes déjà envoyées, qui restent sur les flèches du clavier.

## [0.1.0-alpha.11] - 2026-12-21

### Ajouté

- Issues GitHub, dans un onglet de Dépôt courant : liste avec filtres (état, les miennes, assignées, label, texte), détail avec commentaires et événements, commentaire, modification du titre et de la description, assignés, labels et jalon, fermeture comme terminée ou non planifiée, réouverture.
- Nouvelle issue depuis l’application : modèles Markdown du dépôt, aperçu, assignés et labels, puis un résumé à confirmer. Le menu Dépôt › Nouvelle issue… ouvre ce formulaire. Les formulaires d’issue YAML ne sont pas pris en charge.
- GitHub Actions, dans un onglet de Dépôt courant : dernières exécutions avec filtres (statut, workflow, branche), jobs, étapes et durées, log d’un job avec couleurs, recherche et copie, et relance de tous les jobs ou de ceux en échec après confirmation. Les exécutions en cours se mettent à jour seules.
- Notification à la fin des workflows lancés par un push fait dans NEXORA, avec un lien vers les exécutions.

### Modifié

- Les labels des pull requests ont leur couleur GitHub, et la colonne de gauche de Dépôt courant est un peu plus large. L’onglet « Pull requests » s’appelle « PR ».

## [0.1.0-alpha.10] - 2026-12-21

### Modifié

- Stage et unstage : le fichier change de section dès le clic, sans attendre Git. L’état du dépôt est aussi relu plus vite après chaque action.
- Pull requests : le titre et la description s’affichent dès le clic ; les commits, fichiers, commentaires et checks sont lus en même temps au lieu de l’un après l’autre.
- Le résumé du commit passe à la ligne et son champ s’agrandit quand le texte atteint le bord.

## [0.1.0-alpha.9] - 2026-12-21

### Ajouté

- Rebase avec aperçu (menu d’une branche, ou Branche › Rebaser la branche courante…) : la branche se choisit dans le dialogue, qui montre avant le rebase les commits rejoués, les nouveaux commits de la branche, le premier commit qui sera en conflit avec ses fichiers (Git 2.40 ou plus récent), et prévient si un push forcé sera nécessaire ou si des commits de merge ne sont pas gardés. Les modifications non commitées sont mises de côté puis remises en place.
- « Passer ce commit » dans la bannière d’un rebase arrêté sur un conflit, après confirmation.
- Reset sur un commit : un dialogue montre les commits retirés et les fichiers concernés, avec le choix entre garder les modifications indexées (soft, nouveau), les garder non indexées (mixed) ou ne pas les garder (hard). Un reset hard signale les fichiers non commités qui seront perdus.
- Historique : graphe des branches à gauche des commits, pour la branche courante ou toutes les branches (sauf dans une recherche ou l’historique d’un fichier).
- Dossier des dépôts : les dépôts clonés ou créés vont par défaut dans `C:\Nexora\Github`, créé au premier usage. Le dossier se change dans Paramètres › GitHub.
- « Déplacer dans le dossier des dépôts… » au clic droit sur un projet ou un dépôt GitHub situé ailleurs, y compris sur un autre disque.
- Clé API Gemini dans Paramètres › Git, avec un test de connexion, pour le bouton ✨ du formulaire de commit.

### Modifié

- « Toutes les branches » ne montre plus les commits internes des stashes, qui ont leur onglet.
- Le bouton ✨ rédige le message de commit avec Gemini et votre clé, à la place de l’ancien serveur. Il lit jusqu’à 64 Kio des modifications indexées et dit pourquoi quand il échoue.

### Corrigé

- Historique : une recherche tapée rapidement ne reste plus bloquée sur le chargement.
- GitHub : le nom d’un dépôt qui vient d’être cloné ou créé s’affiche aussitôt dans « Dépôt courant ».
- Dialogues de merge et de rebase : la touche Tab atteint aussi le choix de la méthode et le bouton de confirmation.

## [0.1.0-alpha.8] - 2026-12-20

### Ajouté

- Comparaison de branches : commits présents seulement d’un côté ou de l’autre, et statistiques (fichiers, lignes ajoutées et retirées).
- Onglet Tags (menu Branche › Tags…) : liste filtrable, tags pas encore poussés signalés, nouveau tag sur le commit courant, pousser un tag ou tous, supprimer après confirmation.
- « Voir sur GitHub » dans le menu d’un fichier modifié (le fichier sur la branche courante).
- Choisir les relecteurs, les assignés, les labels et le jalon d’une pull request depuis son détail.
- Assistant de conflits : choisir un fichier en conflit montre, conflit par conflit, ma version, la version d’origine et la leur ; on prend l’une, l’autre ou les deux, ou on écrit le résultat, puis le fichier est marqué comme résolu et le suivant s’ouvre.
- Merge avec aperçu (menu d’une branche, ou Branche › Merger dans la branche courante…) : la branche se choisit dans le dialogue, qui montre avant le merge les commits entrants, les fichiers modifiés et ceux qui seront en conflit (Git 2.38 ou plus récent), avec le choix entre commit de merge et squash, et l’option `--no-ff`.
- Créer un dépôt Git pour un projet qui n’en a pas, depuis son onglet Git : première branche au choix et `.gitignore` proposé selon les technologies détectées (modifiable, jamais écrit par-dessus un `.gitignore` existant).

### Corrigé

- Les listes déroulantes placées dans un dialogue s’ouvrent au-dessus de lui au lieu de rester cachées derrière.
- La liste des branches est relue après un merge, un rebase ou un cherry-pick : le dernier commit de chaque branche est à jour.
- Conflits : garder le côté qui a supprimé le fichier fonctionne (le fichier est supprimé) au lieu d’échouer.
- Mises à jour : la phrase d’état passe à la ligne au lieu de sortir du cadre, et le titre « Nouveautés » n’apparaît plus deux fois.

## [0.1.0-alpha.7] - 2026-12-20

### Ajouté

- Paramètres du dépôt (menu Dépôt) : modifier l’URL du remote et les fichiers ignorés (.gitignore).
- Modifier une pull request (titre, description, branche de base) et la passer de brouillon à prête pour relecture, ou l’inverse.
- Commenter, fermer, rouvrir ou fusionner (commit de fusion, squash ou rebase) une pull request depuis son détail, après confirmation.

## [0.1.0-alpha.6] - 2026-12-20

### Ajouté

- Checkout d’une pull request depuis son détail, y compris depuis un fork, pour y pousser des commits.
- Menu d’un fichier modifié : l’afficher dans l’Explorateur, copier son chemin complet ou relatif.
- Réorganiser l’historique depuis le menu d’un commit : le monter ou le descendre, le fusionner par squash dans le précédent, modifier son message, le retirer. Un conflit ne change rien.
- Avertissement, puis confirmation, avant de modifier (amend) un commit déjà poussé.
- Pousser ou supprimer (en local et sur le remote) les tags d'un commit, depuis son menu.
- Menu d'un commit de l'historique : copier le hash, reset de la branche sur ce commit (en gardant ou en annulant les modifications), checkout du commit, le voir sur GitHub.

### Corrigé

- L’avertissement « commits non liés à votre compte GitHub » s’affichait quand les adresses du compte n’avaient pas pu être lues ; votre propre compte était proposé comme co-auteur ; le bouton de l’adresse privée débordait.
- Dans l’onglet GitHub, le filtre des pull requests et la barre du dépôt courant débordaient d’un panneau ou d’une fenêtre étroite.
- Un texte plus long qu’un champ d’une ligne en débordait : il défile maintenant jusqu’au curseur.
- L’historique ne se mettait pas à jour après un cherry-pick, un revert, un reset ou un autre changement.
- Dans la liste des projets, le nom disparaissait (« .. ») quand les badges prenaient toute la place.
- L’infobulle des boutons « … » masquait la première ligne de leur menu.
- Les phrases longues des confirmations et des cases à cocher sortaient de la fenêtre au lieu de passer à la ligne.

## [0.1.0-alpha.5] - 2026-12-20

### Ajouté

- Stage, unstage ou annulation de quelques lignes ou d'un bloc d'un fichier, choisis dans son diff (clic, Maj+clic pour une plage).

### Corrigé

- « Annuler toutes les modifications » laissait les fichiers déjà indexés et ne prenait que les fichiers affichés par le filtre.

## [0.1.0-alpha.4] - 2026-12-20

### Ajouté

- Création d'une pull request depuis la branche courante : formulaire prérempli (titre, modèle du dépôt, branche de base), brouillon, push de la branche si nécessaire, récapitulatif à confirmer avant l'envoi.
- GitHub › Dépôt courant : menus *Dépôt* et *Branche* comme dans GitHub Desktop (push forcé, tags, Explorateur, éditeur, terminal, mise à jour depuis la branche par défaut, comparaison et branche sur GitHub…), et dépôts pas encore sur GitHub, à publier d'ici.

### Modifié

- GitHub n'est plus un onglet des projets : tout est dans la section GitHub, qui s'ouvre sur le dernier dépôt utilisé ; un dépôt de la liste s'y ouvre.
- Interface revue sur tous les écrans : mêmes en-têtes, mêmes onglets et mêmes alignements partout, états signalés par un point de couleur, réglages regroupés en blocs avec les contrôles sur un même bord.
- Barre latérale : les modules pas encore disponibles sont regroupés sous « À venir ».
- Tableau de bord : widgets à la hauteur de leur contenu, activité Git présentée comme une suite de commits.
- Fiche d'un projet : vue d'ensemble sur deux colonnes, nom du projet dans le fil d'Ariane, onglets limités aux modules disponibles.
- Dépôts GitHub : chemins raccourcis, colonnes lisibles sans être coupées.

### Corrigé

- La connexion ou la déconnexion du compte GitHub s'applique aussitôt à toute l'application : les pull requests, *Dépôt courant* et les co-auteurs ne restent plus « non connectés » jusqu'à leur réouverture.
- Barres de défilement visibles partout où un contenu dépasse (listes, panneaux, dialogues, menus, terminaux, champs multilignes), à glisser ou à cliquer.
- La molette ne fait plus défiler la page derrière le bloc survolé.
- Cartes des projets de même largeur ; interrupteurs des paramètres qui débordaient.

## [0.1.0-alpha.3] - 2026-12-20

### Ajouté

- Onglet *Dépôt courant* de la section GitHub disposé comme GitHub Desktop : barre d'outils « Dépôt courant », « Branche courante » et Fetch/Pull/Push origin, listes déroulantes des dépôts et des branches, onglets *Modifications* et *Historique* dans la colonne de gauche, écran « Aucune modification locale » avec l'action suggérée.
- Pull requests du dépôt, en lecture : liste par état (ouvertes, fermées, toutes), les miennes ou celles dont ma revue est demandée, recherche ; détail avec la conversation, les revues, les commits, les fichiers modifiés et les checks.
- Message de commit rédigé par l'assistant (bouton ✨ du formulaire de commit).
- Zoom de toute l'interface au clavier : Ctrl+Plus, Ctrl+Moins, Ctrl+0 (entre 80 et 150 %), terminal compris.
- Réglages d'apparence : échelle de l'interface, taille du texte, densité des listes, transparence Mica sur Windows 11.

### Modifié

- L'assistant de commit répond plus vite : il lit les 6 premiers Kio des modifications indexées.

## [0.1.0-alpha.2] - 2026-12-18

### Modifié

- La connexion à GitHub se fait uniquement par le navigateur : NEXORA ne demande plus de jeton personnel. Les comptes déjà connectés par jeton le restent.

### Corrigé

- Un canal de mises à jour sur lequel rien n'est encore publié n'affiche plus « serveur injoignable » : NEXORA est à jour.

## [0.1.0-alpha.1] - 2026-12-18

### Ajouté

- Application desktop NEXORA : fenêtre principale qui retient sa taille et sa position, instance unique.
- Interface en anglais et en français, choisie selon la langue du système.
- Base de données SQLite locale avec migrations automatiques.
- Shell de l'application : barre latérale personnalisable (ordre, entrées masquées), barre du haut, barre de statut, panneaux inférieur et latéral redimensionnables ; disposition conservée entre les lancements.
- Thèmes sombre et clair (ou celui du système), couleur d'accent au choix, option de réduction des animations.
- Palette de commandes (Ctrl+K) et raccourcis clavier, avec leur liste (Ctrl+/).
- Paramètres de langue et d'apparence ; changement de langue sans redémarrage. Les préférences sont enregistrées dans la base de données.
- Fichier de log quotidien (conservé 14 jours) dont les tokens et mots de passe sont masqués ; niveau de log réglable sans redémarrage.
- Sauvegarde automatique de la base avant chaque mise à jour de son schéma ; une base créée par une version plus récente n'est jamais modifiée et un message explique pourquoi l'application ne démarre pas.
- Tâches de fond affichées dans la barre de statut, avec pause, reprise et annulation.
- Une vue en erreur affiche un message et un bouton pour réessayer au lieu de vider la fenêtre.
- Projets GitHub trouvés automatiquement : à chaque lancement, NEXORA parcourt tout l'ordinateur en arrière-plan (lecture seule, priorité basse) et range les dépôts GitHub dans *Projects*, avec leur branche et leurs technologies. Les dossiers système, les caches et les dépendances sont ignorés ; un fichier `.nexora-ignore` exclut un dossier. Le bouton « Refresh » relance la recherche sans redémarrer.
- Ajout à la main d'un dossier de projet, même s'il n'est pas sur GitHub ; suppression d'un projet de l'ordinateur (envoi à la Corbeille après avoir tapé son nom).
- Les clones d'un même dépôt sont signalés ; un projet dont le dossier a disparu est marqué comme tel, jamais supprimé.
- Statut Git de chaque projet dans *Projects* : branche, fichiers modifiés, indexés et non suivis, conflits, commits en avance ou en retard. Il est relu après chaque recherche et à l'ajout d'un dossier ; un message explique comment installer Git s'il est absent ou trop ancien (2.30 minimum). Le chemin de `git` est réglable.
- Liste des projets plus complète : logo du langage, chemin raccourci, tags, dernière ouverture, filtre des favoris ; double-clic ou Entrée ouvre un projet ; au-delà de 1 000 projets, « Load more » affiche la suite.
- Projets favoris épinglés dans la barre latérale (étoile dans la liste).
- En développement, logs colorés dans la console.
- Terminal intégré dans le panneau inférieur (Ctrl+J) : PowerShell 7, Windows PowerShell, invite de commandes, Git Bash, distributions WSL ou un shell personnalisé. Couleurs du thème, liens cliquables, emojis et caractères CJK, copier-coller (Ctrl+Shift+C / Ctrl+Shift+V, clic droit), confirmation avant de coller plusieurs lignes. Le shell et les programmes lancés depuis le terminal s'arrêtent avec lui, même si NEXORA plante. Police, curseur et clic droit se règlent dans *Settings › Terminal*.
- « Open in terminal » dans le menu d'un projet ouvre le terminal dans son dossier.
- Les chemins de fichiers affichés dans le terminal sont cliquables : le fichier s'ouvre dans Visual Studio Code à la bonne ligne, sinon il est montré dans l'Explorateur.
- Outillage de développement : commandes Task, lint, tests, intégration continue.
- *Settings › Projects* : où chercher, disques inclus, exclusions personnalisées (dossier, nom, motif, limitées à un dossier), test d'un chemin, exclusions par défaut désactivables, projets masqués à réafficher, travail en arrière-plan.
- La liste des projets reste à jour sans nouvelle recherche : dossiers déplacés ou supprimés, changements de branche, statut Git des favoris mis à jour en direct.
- Recherche planifiée pendant votre absence et sur secteur, mise en pause sur batterie, ralentie quand l'ordinateur est occupé ; « Search a folder for projects… » pour parcourir un seul dossier ou disque.
- Sous-modules comptés sous leur dépôt, monorepos et leurs modules, langage principal déduit des fichiers.
- Sauvegardes de la base de NEXORA : chaque jour (7 gardées), à la demande, restauration en un clic avec redémarrage (*Settings › General*) ; vérification de la base au démarrage.
- Liste des projets : recherche floue, filtres combinables, tris, regroupements, affichage en cartes, vues sauvegardées, actions sur plusieurs projets, menu au clic droit et raccourcis (`Ctrl+P` pour aller à un projet).
- Projets archivés et masqués, tags, nom affiché, description et notes, retrait de NEXORA sans toucher aux fichiers, projet déplacé à retrouver.
- « Open in the editor » : VS Code, Cursor, IDE JetBrains, Visual Studio, Sublime Text ou une ligne de commande personnalisée ; éditeur par défaut et par projet.
- Vue d'un projet : en-tête, vue d'ensemble, terminal, paramètres, activité récente ; le dernier onglet est rouvert.
- Onglet Git d'un projet : modifications par section, diff coloré unifié ou côte à côte, stage et unstage (Espace, glisser-déposer), annulation confirmée, zone de commit (brouillon, amend, Ctrl+Entrée, avertissements), fetch, pull, push, historique avec recherche, branches et stashes.
- `Ctrl+Maj+B` pour changer de branche ; tableau de tous les dépôts Git avec fetch groupé ; fetch automatique optionnel.
- Connexion à GitHub par le navigateur (code à saisir) ou par jeton personnel, gardé dans le coffre du système ; quota de l'API dans la barre d'état.
- Section GitHub : tous les dépôts GitHub de l'ordinateur avec leur état de synchronisation vérifié, et une vue façon GitHub Desktop (bouton unique, co-auteurs, annulation du dernier commit, conflits, cherry-pick, revert, tags, merge, squash, rebase, comparaison de branches, « laisser ou emporter » les modifications).
- Cloner, créer et publier un dépôt, forker et synchroniser un fork ; onglet GitHub de la vue projet.
- Plusieurs terminaux en onglets (Ctrl+Maj+T) : renommage par double-clic, duplication, réordonnancement, indicateurs de programme en cours, de code de sortie et de nouvelle sortie.
- Splits horizontaux et verticaux imbriqués, navigation par Alt+flèches, agrandissement d'un volet ; recherche dans la sortie (Ctrl+F, casse, expression régulière).
- Vue *Terminals* avec la liste de tous les terminaux regroupés par projet, et onglet *Terminals* d'un projet limité à ses terminaux.
- Profils de terminal (shell, arguments, dossier, variables, commande de démarrage approuvée), globaux ou par projet, et profils suggérés d'après les fichiers du projet.
- Commandes enregistrées et commandes détectées (`package.json`, Go, Cargo, Compose, `Taskfile.yml`, `Makefile`) : jamais exécutées sans votre accord, boutons de lancement dans la vue projet et dans la palette, historique des exécutions avec leur code de sortie.
- Les terminaux, leur disposition et leur ancienne sortie reviennent au démarrage, sans relancer aucune commande ; la sortie récente revient aussi après un rechargement de l'interface.
- Confirmation avant de fermer un terminal ou NEXORA quand un programme tourne encore ; shell par défaut, nombre de terminaux et taille de l'historique réglables.
- Palette (Ctrl+K) : retrouve les commandes, les commandes enregistrées et les projets au même endroit, avec les préfixes `>` (commandes) et `p:` (projets) ; vos choix fréquents remontent en tête. Sur un projet, Ctrl+Entrée l'ouvre dans l'éditeur et Alt+Entrée ouvre un terminal dans son dossier.
- Tableau de bord personnalisable : projets récents, favoris, modifiés récemment, dépôts à traiter (conflits, modifications, commits à pousser ou à récupérer), activité Git, terminaux actifs, raccourcis et état de la recherche de projets. Le bouton « Personnaliser » permet d'ajouter, retirer, déplacer et redimensionner les widgets ; la disposition est retenue.
- Notifications : NEXORA vous prévient quand un push, un pull, un fetch ou un commit se termine ou échoue, quand des conflits apparaissent, quand une commande lancée depuis NEXORA échoue ou qu'une longue commande se termine, quand la connexion GitHub expire ou que son quota s'épuise, et quand de nouveaux projets sont trouvés. Les notifications d'une même rafale sont regroupées (« 3 push terminés ») et chacune propose d'ouvrir l'élément concerné.
- Paramètres : une recherche retrouve n'importe quel paramètre par son nom, sa description ou sa clé ; nouvelles sections Git (exécutable, stratégie de pull, fetch automatique, branches protégées), Confidentialité (ce qui reste sur votre ordinateur, effacement de l'historique de recherche et des notifications) et Avancé (niveau de log, dossiers). Un paramètre modifié se signale et se rétablit en un clic.
- Démarrage : NEXORA peut s'ouvrir avec Windows et s'ouvrir sur la page de votre choix (là où vous vous étiez arrêté, le tableau de bord ou les projets).
- Mises à jour automatiques : NEXORA vérifie au démarrage puis chaque jour s'il existe une nouvelle version, la télécharge en arrière-plan et l'installe quand vous choisissez « Installer et redémarrer » (Paramètres › Mises à jour), après une sauvegarde de vos données. Chaque version est signée : une mise à jour falsifiée est refusée. Canal stable ou bêta.

### Modifié

- NEXORA est réécrit en Rust, avec une interface native (GPUI) sans WebView : démarrage plus rapide, moins de mémoire, frappe plus réactive dans les terminaux. Vos projets, paramètres, connexion GitHub et terminaux sont repris tels quels, et l'installateur met à jour l'ancienne version en place.
- L'application est utilisable entièrement au clavier et avec le Narrateur.

### Corrigé

- Git ne peut plus attendre indéfiniment des identifiants quand NEXORA est lancé depuis un terminal de VS Code (programme `askpass` hérité désactivé).

