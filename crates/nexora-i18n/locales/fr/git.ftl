git-all-columns-branch = Branche
git-all-columns-changes = Modifications
git-all-columns-lastCommit = Dernier commit
git-all-columns-name = Dépôt
git-all-columns-sync = Synchro
git-all-description =
    { $count ->
         [0] Aucun dépôt
         [one] { $count } dépôt
        *[other] { $count } dépôts
    } sur cet ordinateur
git-all-fetchSelection =
    { $count ->
         [0] Fetch
         [one] Fetch de { $count } dépôt
        *[other] Fetch de { $count } dépôts
    }
git-all-fetchStarted =
    { $count ->
         [one] Fetch de { $count } dépôt lancé
        *[other] Fetch de { $count } dépôts lancé
    }
git-all-filter-behind = En retard
git-all-filter-conflicts = Conflits
git-all-filter-detached = HEAD détaché
git-all-filter-modified = Modifiés
git-all-filter-unpushed = Non poussés
git-all-filters = Filtres
git-all-label = Dépôts
git-all-noMatch = Aucun dépôt ne correspond aux filtres.
git-all-noUpstream = Pas d'upstream
git-all-none = Aucun dépôt Git pour l'instant.
git-all-search = Rechercher un dépôt
git-all-title = Dépôts Git
git-branches-actions = Actions de { $branch }
git-branches-aheadBehind = ↑{ $ahead } ↓{ $behind }
git-branches-bring = Les emporter
git-branches-changesDescription = Que deviennent vos modifications sur { $branch } ?
git-branches-changesHelp = Les modifications laissées sont gardées dans un stash rattaché à cette branche et vous sont proposées à votre retour.
git-branches-changesTitle = Vous avez des modifications locales
git-branches-checkout = Checkout
git-branches-compareWith = Comparer avec { $branch }
git-branches-create = Créer
git-branches-created = Branche { $branch } créée
git-branches-current = Actuelle
git-branches-deleteAction = Supprimer…
git-branches-deleteAnyway = Supprimer quand même
git-branches-deleteOnRemote = Supprimer sur le remote
git-branches-deleteRemoteAction = Supprimer sur le remote…
git-branches-deleted = Branche { $branch } supprimée
git-branches-deleteCurrent = Le dépôt passe sur { $branch }, puis la branche est supprimée sur cet ordinateur.
git-branches-dirtyDescription = Vos modifications seraient écrasées par cette branche. Les mettre de côté (stash), puis changer de branche ? Vous les retrouverez dans l'onglet Stashes.
git-branches-dirtyTitle = Des modifications locales gênent
git-branches-fromBranch = À partir de { $branch }
git-branches-fromHead = Le commit actuel (HEAD)
git-branches-gone = Upstream supprimée
git-branches-invalidName = Ce nom de branche n'est pas valide.
git-branches-leave = Les laisser sur { $branch }
git-branches-local = Locales
git-branches-merge = Merger
git-branches-mergeInto = Merger { $branch } dans { $current }
git-branches-merged = { $branch } mergée
git-branches-name = Nom
git-branches-new = Nouvelle branche
git-branches-newFrom = Nouvelle branche depuis { $branch }…
git-branches-newName = Nouveau nom
git-branches-newTitle = Nouvelle branche
git-branches-none = Aucune branche
git-branches-publishRenamed = La publier sous le nouveau nom
git-branches-rebase = Rebaser
git-branches-rebaseOnto = Rebaser { $current } sur { $branch }
git-branches-rebased = Rebasé sur { $branch }
git-branches-recent = Récentes
git-branches-remote = Distantes
git-branches-remoteDeleteEveryone = La branche disparaît pour tous ceux qui utilisent ce remote.
git-branches-remoteDeleteTitle = Supprimer { $branch } sur le remote ?
git-branches-rename = Renommer
git-branches-renameAction = Renommer…
git-branches-renameTitle = Renommer { $branch }
git-branches-renamed = Branche renommée en { $branch }
git-branches-search = Rechercher une branche
git-branches-squash = Squash and merge
git-branches-squashInto = Squash and merge de { $branch } dans { $current }
git-branches-squashWhat = Toutes les modifications de la branche sont indexées sur la branche courante ; vous écrivez ensuite un seul commit.
git-branches-squashed = Modifications de { $branch } indexées : écrivez le commit
git-branches-startPoint = À partir de
git-branches-stashAndSwitch = Stash et changer de branche
git-branches-switchToIt = Passer sur la nouvelle branche
git-branches-switched = Vous êtes sur { $branch }
git-branches-unmergedLost =
    { $count ->
         [one] { $count } commit de cette branche n'existe nulle part ailleurs : il sera perdu.
        *[other] { $count } commits de cette branche n'existent nulle part ailleurs : ils seront perdus.
    }
git-branches-unmergedTitle = Supprimer { $branch } ?
git-changes-asList = Afficher en liste
git-changes-asTree = Afficher en arborescence
git-changes-clean = Aucune modification : l'arbre de travail est propre.
git-changes-discard =
    { $count ->
         [one] Annuler les modifications…
        *[other] Annuler les modifications de { $count } fichiers…
    }
git-changes-dropHere = Glissez des fichiers ici
git-changes-actions = Actions de { $path }
git-changes-filter = Filtrer les fichiers
git-changes-history = Historique de ce fichier
git-changes-ignoreExtension = Ignorer tous les fichiers { $pattern }
git-changes-ignoreFile = Ignorer ce fichier
git-changes-ignored = { $pattern } ajouté au .gitignore
git-changes-label = Fichiers modifiés
git-changes-openInEditor = Ouvrir dans l'éditeur
git-changes-openInNexora = Ouvrir dans NEXORA
git-changes-root = Dossier racine
git-changes-sections-changes = Modifications
git-changes-sections-conflicts = Conflits
git-changes-sections-staged = Indexés (staged)
git-changes-sections-untracked = Non suivis
git-changes-stage = Stage
git-changes-stageEverything = Stage toutes les modifications
git-changes-stageFile = Stage { $path }
git-changes-discardFile = Annuler les modifications de { $path }…
git-changes-stageSection = Stage tous les fichiers de « { $section } »
git-changes-unstage = Unstage
git-changes-unstageAll = Tout unstage
git-changes-unstageFile = Unstage { $path }
git-commit-amend = Modifier le dernier commit (amend)
git-commit-amendButton = Modifier le commit sur { $branch }
git-commit-author = En tant que { $name } <{ $email }>
git-commit-button = Commit sur { $branch }
git-commit-change = Modifier
git-commit-confirm = Commit
git-commit-confirmTitle = Faire le commit quand même ?
git-commit-conflicts = Le commit redevient possible une fois tous les conflits résolus. Choisissez un fichier pour commencer.
git-commit-counter = Gardez le titre sous { $soft } caractères, { $max } au plus.
git-commit-description = Description du commit
git-commit-descriptionPlaceholder = Description
git-commit-failedOutput = Ce que Git a affiché :
git-commit-label = Commit
git-commit-lastUnpushed = Dernier commit, non poussé : { $subject }
git-commit-noIdentity = Git ne connaît pas encore votre nom ni votre adresse e-mail.
git-commit-protected = { $branch } est une branche protégée : les commits passent d'habitude par une pull request.
git-commit-setIdentity = Les indiquer
git-commit-suggest = Rédiger le message à partir des modifications indexées
git-commit-title = Titre du commit
git-commit-titlePlaceholder = Résumé (obligatoire)
git-commit-undo = Annuler
git-commit-undoTitle = Annuler le dernier commit ?
git-commit-undoWhat = « { $subject } » est retiré ; ses modifications restent indexées.
git-commit-undone = Commit annulé : ses modifications sont indexées
git-commit-warnLarge = { $path } est volumineux ({ $size })
git-commit-warnSecret = { $path } contient peut-être des identifiants
git-compare-commits = Commits
git-compare-noCommit = Aucun commit.
git-compare-summary =
    { $head } a { $ahead ->
         [0] aucun commit
         [one] { $ahead } commit
        *[other] { $ahead } commits
    } que { $base } n'a pas, et il lui manque { $behind ->
         [0] aucun de ses commits
         [one] { $behind } de ses commits
        *[other] { $behind } de ses commits
    }.
git-compare-title = { $head } comparée à { $base }
git-conflicts-ours = Garder tout mon fichier
git-conflicts-theirs = Garder tout leur fichier
git-conflicts-oursDeleted = Garder ma suppression
git-conflicts-theirsDeleted = Garder leur suppression
git-conflicts-bothModified = Modifié des deux côtés
git-conflicts-bothAdded = Ajouté des deux côtés, avec des contenus différents
git-conflicts-bothDeleted = Supprimé ou renommé des deux côtés
git-conflicts-deletedByUs = Supprimé de mon côté, modifié du leur
git-conflicts-deletedByThem = Modifié de mon côté, supprimé du leur
git-conflicts-addedByUs = Ajouté de mon côté seulement
git-conflicts-addedByThem = Ajouté de leur côté seulement
git-conflicts-rebaseSides = Pendant un rebase, les côtés sont inversés : « ma version » est la branche sur laquelle vous rebasez, « leur version » est votre commit rejoué.
git-conflicts-position = Conflit { $number } sur { $count }
git-conflicts-previous = Conflit précédent
git-conflicts-next = Conflit suivant
git-conflicts-nextOpen = Suivant à résoudre
git-conflicts-takeOurs = Prendre la mienne
git-conflicts-takeTheirs = Prendre la leur
git-conflicts-takeBoth = Prendre les deux
git-conflicts-base = Version d’origine
git-conflicts-noBase = La version d’origine n’est pas disponible pour ces lignes.
git-conflicts-noLines = Aucune ligne dans cette version.
git-conflicts-result = Résultat
git-conflicts-resultHint = Prenez une version ci-dessus, ou écrivez le résultat ici
git-conflicts-stateOpen = À résoudre
git-conflicts-stateOurs = Ma version
git-conflicts-stateTheirs = Leur version
git-conflicts-stateBoth = La mienne, puis la leur
git-conflicts-stateEdited = Modifié à la main
git-conflicts-stateRemoved = Ces lignes seront supprimées
git-conflicts-progress = Résolus : { $done }/{ $count }
git-conflicts-markResolved = Marquer comme résolu
git-conflicts-noneLeft = Plus aucun conflit dans ce fichier
git-conflicts-noneLeftWhat = Il a été résolu en dehors de l’assistant. Marquez-le comme résolu pour continuer.
git-conflicts-broken = Les marqueurs de conflit sont incomplets
git-conflicts-brokenWhat = Ouvrez le fichier dans votre éditeur pour les corriger, ou gardez une version du fichier entier.
git-conflicts-whole = Une version est à choisir
git-conflicts-wholeWhat = Ce fichier ne peut pas être fusionné ligne par ligne. Gardez un côté avec les boutons ci-dessus.
git-diff-added = Ajouté
git-diff-after = Après
git-diff-before = Avant
git-diff-binary = Fichier binaire : pas de texte à comparer.
git-diff-copied = Copié de { $from } en { $to } ({ $similarity } % de similarité)
git-diff-deleted = Supprimé
git-diff-empty = Aucune différence à afficher.
git-diff-ignoreWhitespace = Ignorer les espaces
git-diff-label = Modifications de { $path }
git-diff-layout = Présentation du diff
git-diff-mode = Mode modifié de { $from } à { $to }
git-diff-modified = Modifié
git-diff-noImage = Absent
git-diff-noNewline = Pas de saut de ligne en fin de fichier
git-diff-renamed = Renommé de { $from } en { $to } ({ $similarity } % de similarité)
git-diff-showAnyway = L'afficher quand même
git-diff-split = Côte à côte
git-diff-tooLarge = Gros diff ({ $size }) : non chargé automatiquement.
git-diff-unified = Unifié
git-discard-confirm = Annuler les modifications
git-discard-description = Les modifications des fichiers suivis sont perdues pour Git ; NEXORA en garde une copie dans son dossier de données (discarded). Les fichiers non suivis vont à la corbeille.
git-discard-more =
    { $count ->
         [one] et { $count } autre fichier
        *[other] et { $count } autres fichiers
    }
git-discard-title =
    { $count ->
         [one] Annuler les modifications de ce fichier ?
        *[other] Annuler les modifications de { $count } fichiers ?
    }
git-discard-tracked = { $path } : modifications perdues
git-discard-untracked = { $path } : déplacé dans la corbeille
git-header-aheadTitle =
    { $count ->
         [0] Rien à pousser
         [one] { $count } commit à pousser
        *[other] { $count } commits à pousser
    }
git-header-behindTitle =
    { $count ->
         [0] Rien à récupérer
         [one] { $count } commit à récupérer
        *[other] { $count } commits à récupérer
    }
git-header-detached = HEAD détaché
git-header-fetch = Fetch
git-header-fetchedAt = Fetch { $when }
git-header-forcePush = Push forcé…
git-header-lastCommit = Dernier commit par { $author }
git-header-neverFetched = Jamais de fetch
git-header-noBranch = Aucune branche
git-header-noRemote = Aucun remote
git-header-notPublished = Non publiée
git-header-publish = Publier
git-header-pull = Pull
git-header-push = Push
git-header-pushOptions = Options du push
git-header-pushTags = Push avec les tags
git-header-switchBranch = Changer de branche (Ctrl+Maj+B)
git-header-tracking = Suit { $upstream }
git-history-actions = Actions de { $hash }
git-history-allBranches = Toutes les branches
git-history-branchHere = Nouvelle branche depuis ce commit…
git-history-branchTitle = Nouvelle branche depuis { $hash }
git-history-cherryPick = Cherry-pick sur la branche courante
git-history-cherryPicked = { $hash } appliqué
git-history-cherryTitle = Cherry-pick de { $hash } ?
git-history-cherryWhat = Les modifications de « { $subject } » sont appliquées sur la branche courante dans un nouveau commit.
git-history-clearFile = Afficher tous les fichiers
git-history-copyHash = Copier le hash
git-history-createTag = Créer le tag
git-history-currentBranch = Cette branche
git-history-empty = Aucun commit pour l'instant.
git-history-fileFilter = Fichier : { $path }
git-history-files = Fichiers modifiés
git-history-hashCopied = Hash copié
git-history-label = Commits
git-history-merge = Merge
git-history-more = Charger plus de commits
git-history-noResult = Aucun commit trouvé.
git-history-revert = Revert de ce commit
git-history-revertTitle = Revert de { $hash } ?
git-history-revertWhat = Un nouveau commit annule les modifications de « { $subject } ».
git-history-reverted = { $hash } annulé (revert)
git-history-scope = Historique de
git-history-search = Rechercher messages, auteurs, hashs
git-history-tagHere = Taguer ce commit…
git-history-tagMessage = Message
git-history-tagMessageHelp = Avec un message, le tag est annoté.
git-history-tagTitle = Taguer { $hash }
git-history-tagged = Tag { $tag } créé
git-history-truncated = Ce commit est trop gros : ses fichiers sont listés sans leurs modifications.
git-identity-description = Enregistrée comme auteur de vos commits.
git-identity-email = Adresse e-mail
git-identity-global = Tous les dépôts (configuration globale)
git-identity-name = Nom
git-identity-repository = Ce dépôt seulement
git-identity-save = Enregistrer
git-identity-scope = S'applique à
git-identity-title = Identité Git
git-left-discard = Abandonner
git-left-discardTitle = Abandonner les modifications laissées ?
git-left-discardWhat = Les modifications laissées sur { $branch } sont perdues.
git-left-message = Vous avez laissé des modifications sur { $branch }.
git-left-restore = Les restaurer
git-left-restored = Modifications restaurées
git-letters-A = Ajouté
git-letters-C = Copié
git-letters-D = Supprimé
git-letters-M = Modifié
git-letters-R = Renommé
git-letters-T = Type modifié
git-letters-U = Conflit
git-letters-untracked = Non suivi
git-operation-abort = Abandonner
git-operation-abortTitle = Abandonner l'opération ?
git-operation-abortWhat = Le dépôt revient à son état d'avant l'opération ; les résolutions en cours sont perdues.
git-operation-aborted = Opération abandonnée
git-operation-conflictsLeft =
    { $count ->
         [one] { $count } fichier encore en conflit.
        *[other] { $count } fichiers encore en conflit.
    }
git-operation-continue = Continuer
git-operation-continued = Opération poursuivie
git-operation-skip = Passer ce commit
git-operation-skipTitle = Passer ce commit ?
git-operation-skipWhat = Le commit en cours est retiré de la branche, avec ses modifications et les résolutions en cours. Le rebase continue avec le suivant.
git-operation-skipped = Commit passé
git-picker-create = Créer une branche de ce nom…
git-picker-empty = Aucune branche trouvée.
git-picker-label = Changer de branche
git-picker-noProject = Ouvrez un projet pour changer sa branche.
git-picker-placeholder = Nom de la branche
git-pull-autostash = Stash, pull et restaurer
git-pull-dirtyDescription = Les mettre de côté pendant le pull et les restaurer ensuite (stash automatique) ?
git-pull-dirtyTitle = Vous avez des modifications locales
git-push-forceConfirm = Push forcé
git-push-forceLease = Les commits de { $upstream } sont remplacés par les vôtres, seulement si personne n'a poussé depuis votre dernier fetch (--force-with-lease).
git-push-forceLost = Les commits présents uniquement sur le remote sont perdus pour tout le monde.
git-push-forceTitle = Push forcé de { $branch } ?
git-push-publish = Publier
git-push-publishDescription = La branche est envoyée sur { $remote } sous le nom { $branch } et la suit désormais.
git-push-publishTitle = Publier { $branch } ?
git-push-pullThenPush = Pull, puis push
git-push-rejectedDescription = { $upstream } contient des commits que vous n'avez pas encore. Récupérez-les d'abord (pull), puis refaites le push.
git-push-rejectedTitle = Push refusé
git-stash-applied = Stash appliqué
git-stash-apply = Appliquer
git-stash-description = Vos modifications sont mises de côté et l'arbre de travail redevient propre. Restaurez-les plus tard depuis cet onglet.
git-stash-drop = Supprimer
git-stash-dropConfirm = Supprimer
git-stash-dropLost = Les modifications de « { $message } » sont perdues.
git-stash-dropTitle = Supprimer ce stash ?
git-stash-empty = Aucun stash
git-stash-emptyDescription = Un stash met vos modifications de côté pour changer de branche ou faire un pull.
git-stash-label = Stashes
git-stash-message = Message
git-stash-new = Mettre de côté (stash)
git-stash-pop = Restaurer (pop)
git-stash-popped = Stash restauré et retiré
git-stash-save = Stash
git-stash-saved = Modifications mises de côté
git-stash-stagedOnly = Seulement les modifications indexées
git-stash-title = Mettre les modifications de côté
git-stash-untracked = Inclure les fichiers non suivis
git-view-actions = Actions
git-view-branches = Branches
git-view-changes =
    { $count ->
         [0] Modifications
        *[other] Modifications ({ $count })
    }
git-view-history = Historique
git-view-installGit = Installez Git pour Windows, puis relancez NEXORA, ou choisissez git.exe dans Paramètres › Git.
git-view-large = Gros dépôt : { $files } fichiers suivis, { $size }. Certaines lectures peuvent prendre du temps.
git-view-notARepo = Ce projet n'est pas un dépôt Git
git-view-notARepoDescription = NEXORA ne trouve pas de dépôt Git dans son dossier. Vous pouvez en créer un pour suivre ses modifications.
git-view-operation-bisect = Un bisect est en cours (git bisect reset le termine).
git-view-operation-cherry-pick = Un cherry-pick est en cours. Résolvez les conflits, puis continuez ; ou annulez-le.
git-view-operation-merge = Un merge est en cours. Résolvez les conflits, puis continuez ; ou annulez-le.
git-view-operation-rebase = Un rebase est en cours. Résolvez les conflits puis continuez, passez ce commit, ou abandonnez.
git-view-operation-revert = Un revert est en cours. Résolvez les conflits, puis continuez ; ou annulez-le.
git-view-pickFile = Sélectionnez un fichier pour voir ses modifications.
git-view-sections = Sections Git
git-view-stashes = Stashes
git-view-truncated = Seuls les { $count } premiers fichiers modifiés sont listés.
git-desktop-changes = Modifications
git-desktop-history = Historique
git-desktop-stashed = Modifications en stash
git-desktop-noChanges = Aucune modification locale
git-desktop-noChangesDescription = Ce dépôt n'a aucune modification non commitée. Voici quelques suggestions pour la suite.
git-desktop-publishTitle = Publier votre branche
git-desktop-publishDescription = La branche courante n'est pas encore sur GitHub. Publiez-la pour partager vos commits.
git-desktop-publishButton = Publier la branche
git-desktop-pullTitle = Récupérer les commits d'origin
git-desktop-pullDescription =
    { $count ->
         [one] La branche distante a { $count } commit qui n'est pas encore sur votre ordinateur.
        *[other] La branche distante a { $count } commits qui ne sont pas encore sur votre ordinateur.
    }
git-desktop-pullButton = Pull origin
git-desktop-pushTitle = Pousser vos commits vers origin
git-desktop-pushDescription =
    { $count ->
         [one] Vous avez { $count } commit local en attente de push vers GitHub.
        *[other] Vous avez { $count } commits locaux en attente de push vers GitHub.
    }
git-desktop-pushButton = Push origin
git-desktop-fetchTitle = Chercher des nouveautés sur GitHub
git-desktop-fetchDescription = Votre branche est à jour par rapport au dernier fetch. Lancez un fetch d'origin pour vérifier s'il y a de nouveaux commits.
git-desktop-fetchButton = Fetch origin
git-desktop-pullRequests = PR
git-desktop-issues = Issues
git-desktop-actions = Actions
git-desktop-releases = Releases
git-desktop-code = Code
git-desktop-tabs = Parties du dépôt
git-lines-added = Ligne ajoutée { $line }
git-lines-clear = Effacer la sélection
git-lines-count =
    { $count ->
        [one] { $count } ligne sélectionnée
       *[other] { $count } lignes sélectionnées
    }
git-lines-deleted = Ligne supprimée { $line }
git-lines-discard = Annuler…
git-lines-discardDescription = Le reste de { $path } ne change pas. Une copie du fichier est gardée dans le dossier de données de NEXORA.
git-lines-discardHunk = Annuler…
git-lines-discardTitle =
    { $count ->
        [one] Annuler { $count } ligne modifiée ?
       *[other] Annuler { $count } lignes modifiées ?
    }
git-lines-refused = Ces lignes ne peuvent pas être prises sans leurs voisines, ou le fichier a changé entre-temps. Rien n'a été modifié.
git-lines-stage = Stage des lignes
git-lines-stageHunk = Stage de ce bloc
git-lines-unstage = Unstage des lignes
git-lines-unstageHunk = Unstage de ce bloc
git-history-checkoutMenu = Faire un checkout de ce commit
git-history-checkout = Checkout
git-history-checkoutTitle = Checkout de { $hash } ?
git-history-checkoutWhat = Vous ne serez sur aucune branche (HEAD détaché) : un commit fait là n’appartient à aucune branche tant que vous n’en créez pas une.
git-history-checkedOut = Checkout de { $hash } fait
git-history-reset = Reset sur ce commit…
git-history-resetTitle = Reset de { $branch } sur { $hash } ?
git-history-resetConfirm = Reset
git-history-resetPushed = { $count ->
    [one] L’un d’eux est déjà poussé : le prochain push de la branche devra être forcé.
   *[other] { $count } d’entre eux sont déjà poussés : le prochain push de la branche devra être forcé.
}
git-history-resetDone = { $branch } remis sur { $hash }
git-history-resetNone = Ce commit est déjà le dernier de la branche.
git-history-viewOnGithub = Voir sur GitHub
git-commit-amendPushed = Déjà poussé sur { $upstream } : l’amend réécrit ce commit, et le prochain push devra être forcé.
git-tags-push = Pousser le tag { $tag }
git-tags-pushed = Tag { $tag } poussé
git-tags-delete = Supprimer le tag { $tag }…
git-tags-deleteTitle = Supprimer le tag { $tag } ?
git-tags-deleteConfirm = Supprimer
git-tags-deleteWhat = Le commit reste ; seul le tag est retiré de ce dépôt.
git-tags-deleteRemote = Le supprimer aussi sur le remote
git-tags-deleted = Tag { $tag } supprimé
git-rewrite-moveUp = Monter (après le commit suivant)
git-rewrite-moveDown = Descendre (avant le commit précédent)
git-rewrite-squash = Squash dans le commit précédent
git-rewrite-reword = Modifier le message…
git-rewrite-drop = Retirer ce commit…
git-rewrite-rewordTitle = Message de { $hash }
git-rewrite-rewordWhat = Le résumé change ; la description du commit est gardée.
git-rewrite-subject = Résumé
git-rewrite-rewordConfirm = Enregistrer
git-rewrite-title = Réécrire l’historique de { $branch } ?
git-rewrite-confirm = Réécrire
git-rewrite-dropTitle = Retirer ce commit ?
git-rewrite-dropConfirm = Retirer
git-rewrite-dropWhat = Ses modifications quittent la branche. Les commits suivants sont rejoués sans elles.
git-rewrite-commits = { $count ->
    [one] Un commit de { $branch } est réécrit.
   *[other] { $count } commits de { $branch } sont réécrits.
}
git-rewrite-moved = Commit déplacé
git-rewrite-squashed = Commits fusionnés par squash
git-rewrite-reworded = Message modifié
git-rewrite-dropped = Commit retiré
git-changes-reveal = Afficher dans l’Explorateur
git-changes-copyPath = Copier le chemin complet
git-changes-copyRelativePath = Copier le chemin relatif
git-changes-pathCopied = Chemin copié
git-view-tags = Tags
git-tags-title = Tags
git-tags-description = Noms donnés à des commits, souvent des versions. Un tag pas encore sur le remote est signalé.
git-tags-filter = Filtrer les tags
git-tags-new = Nouveau tag
git-tags-pushAll = Pousser tous les tags
git-tags-allPushed = Tags poussés
git-tags-annotated = annoté
git-tags-localOnly = non poussé
git-tags-empty = Aucun tag
git-tags-emptyDescription = Taguez le commit courant avec « Nouveau tag », ou n’importe quel commit depuis son menu dans l’historique.
git-tags-noMatch = Aucun tag ne correspond.
git-compare-onlyOn = Seulement sur { $branch } ({ $count })
git-compare-stats = { $files ->
    [0] Aucun fichier modifié
    [one] 1 fichier modifié
   *[other] { $files } fichiers modifiés
  }, +{ $additions } −{ $deletions } (depuis leur séparation)
git-compare-noDifference = Les deux branches ont les mêmes fichiers.
git-init-open = Créer un dépôt Git…
git-init-title = Créer un dépôt Git
git-init-what = Git commence à suivre les fichiers de ce dossier. Rien n’est commité : vos fichiers apparaissent dans Modifications, prêts pour un premier commit.
git-init-branch = Première branche
git-init-branchHint = En général main.
git-init-branchInvalid = Ce n’est pas un nom de branche valide.
git-init-gitignore = .gitignore
git-init-addGitignore = Ajouter un .gitignore
git-init-gitignoreFrom = Proposé pour les technologies détectées : { $technologies }. Modifiez-le à votre guise.
git-init-gitignoreCommon = Aucune technologie détectée : seuls les fichiers locaux habituels sont proposés.
git-init-gitignoreKept = Le projet a déjà un .gitignore : il est conservé.
git-init-confirm = Créer le dépôt
git-init-done = Dépôt Git créé

git-merge-title = Merger dans { $current }
git-merge-branch = Branche à merger
git-merge-method = Méthode
git-merge-commit = Commit de merge
git-merge-confirm = Merger { $branch } dans { $current }
git-merge-upToDate = { $current } contient déjà tous les commits de { $branch } : il n'y a rien à merger.
git-merge-clean =
    { $count ->
        [one] Aucun conflit : le commit de { $branch } rejoint { $current }.
       *[other] Aucun conflit : les { $count } commits de { $branch } rejoignent { $current }.
    }
git-merge-fastForward = Aucun conflit : { $current } avance jusqu'à { $branch } (fast-forward), sans commit de merge.
git-merge-conflicts =
    { $count ->
        [one] 1 fichier sera en conflit. Vous le résoudrez avant de terminer le merge, ou vous l'annulerez.
       *[other] { $count } fichiers seront en conflit. Vous les résoudrez avant de terminer le merge, ou vous l'annulerez.
    }
git-merge-unknown = { $count } commits de { $branch } rejoignent { $current }. Les conflits ne peuvent pas être prévus avec cette version de Git (2.38 ou plus récente nécessaire).
git-merge-commits = Commits entrants ({ $count })
git-merge-files = Fichiers modifiés ({ $count })
git-merge-filesMore = Fichiers modifiés (plus de { $count })
git-merge-moreFiles = Et d'autres fichiers…
git-merge-conflict = conflit
git-merge-noFf = Créer quand même un commit de merge (--no-ff)
git-merge-noBranch = Il n'y a aucune autre branche à merger.

git-rebase-title = Rebaser { $current }
git-rebase-branch = Rebaser sur
git-rebase-confirm = Rebaser sur { $branch }
git-rebase-upToDate = { $current } contient déjà tous les commits de { $branch } : il n'y a rien à rebaser.
git-rebase-forward = { $current } n'a aucun commit à rejouer : elle avance jusqu'à { $branch }.
git-rebase-clean =
    { $count ->
        [one] Aucun conflit : le commit de { $current } est rejoué après ceux de { $branch }.
       *[other] Aucun conflit : les { $count } commits de { $current } sont rejoués après ceux de { $branch }.
    }
git-rebase-stops = Le rebase s'arrêtera sur le commit { $hash }, qui est en conflit. Vous pourrez le résoudre et continuer, passer ce commit, ou abandonner. Les commits suivants peuvent aussi être en conflit.
git-rebase-unknown =
    { $count ->
        [one] Le commit de { $current } est rejoué après ceux de { $branch }. Les conflits n'ont pas pu être prévus (il faut Git 2.40 ou plus récent).
       *[other] Les { $count } commits de { $current } sont rejoués après ceux de { $branch }. Les conflits n'ont pas pu être prévus (il faut Git 2.40 ou plus récent, et 50 commits au plus).
    }
git-rebase-commits = Commits rejoués ({ $count })
git-rebase-incoming = Nouveaux commits de { $branch } ({ $count })
git-rebase-files = Fichiers en conflit ({ $count })
git-rebase-hashes = Les commits rejoués changent de hash. Aucun n'est encore poussé.
git-rebase-pushed =
    { $count ->
        [one] Les commits rejoués changent de hash. L'un d'eux est déjà poussé : le prochain push devra être forcé.
       *[other] Les commits rejoués changent de hash. { $count } sont déjà poussés : le prochain push devra être forcé.
    }
git-rebase-merges =
    { $count ->
        [one] Le commit de merge de la branche n'est pas gardé : seuls les commits qu'il réunit le sont.
       *[other] Les { $count } commits de merge de la branche ne sont pas gardés : seuls les commits qu'ils réunissent le sont.
    }
git-rebase-localChanges = Vos modifications non commitées sont mises de côté pendant le rebase, puis remises en place.
git-rebase-noBranch = Il n'y a aucune autre branche sur laquelle rebaser.

git-reset-mode = Ce que deviennent les modifications
git-reset-soft = Garder indexées (soft)
git-reset-mixed = Garder non indexées (mixed)
git-reset-hard = Ne pas garder (hard)
git-reset-softWhat = Les modifications des commits retirés restent, indexées et prêtes à être commitées à nouveau. Vos fichiers ne changent pas.
git-reset-mixedWhat = Les modifications des commits retirés restent dans vos fichiers, non indexées. Plus rien n'est indexé.
git-reset-hardWhat = Les modifications des commits retirés sont annulées : vos fichiers reviennent à ce commit.
git-reset-hardLocal = Les modifications des commits retirés et vos modifications non commitées sont annulées. Une copie des fichiers modifiés non commités est gardée.
git-reset-commits = Commits retirés ({ $count })
git-reset-filesSoft = Fichiers à nouveau indexés ({ $count })
git-reset-filesMixed = Fichiers laissés modifiés ({ $count })
git-reset-filesHard = Fichiers remis en état ({ $count })
git-reset-uncommitted = non commité
git-desktop-commits = Commits
git-desktop-discussions = Discussions
git-commit-signedGpg = Commits signés (GPG)
git-commit-signedSsh = Commits signés (SSH)
git-commit-signedX509 = Commits signés (X.509)
git-commit-signedNoKey = Signature activée sans clé : définissez user.signingkey, sinon les commits échoueront.
git-view-worktrees = Worktrees et sous-modules
git-worktrees-title = Worktrees
git-worktrees-description = D’autres dossiers du même dépôt, chacun sur sa branche : travaillez sur deux branches sans en quitter une.
git-worktrees-new = Nouveau worktree
git-worktrees-current = ce projet
git-worktrees-main = dossier principal
git-worktrees-locked = verrouillé
git-worktrees-missing = dossier introuvable
git-worktrees-open = Ouvrir
git-worktrees-remove = Supprimer le worktree { $name }…
git-worktrees-removeTitle = Supprimer le worktree { $name } ?
git-worktrees-removeConfirm = Supprimer
git-worktrees-removeWhat = Son dossier part à la corbeille, avec les fichiers que Git ignore.
git-worktrees-branchKept = La branche { $branch } et ses commits restent dans le dépôt.
git-worktrees-commitLost = Il n’est sur aucune branche : les commits faits là après { $hash } peuvent être perdus.
git-worktrees-forgetWhat = Son dossier a déjà disparu : le dépôt l’oublie seulement.
git-worktrees-removed = Worktree supprimé
git-worktrees-added = Worktree créé sur { $branch }
git-worktrees-branch = Branche
git-worktrees-branchHint = Une branche existante, ou le nom d’une nouvelle.
git-worktrees-branchExists = Cette branche existe : elle est ouverte telle quelle.
git-worktrees-branchNew = Nouvelle branche, créée depuis le commit courant.
git-worktrees-folder = Nom du dossier
git-worktrees-add = Créer
git-submodules-title = Sous-modules
git-submodules-description = D’autres dépôts utilisés par celui-ci, chacun à un commit précis.
git-submodules-missing = non téléchargé
git-submodules-upToDate = à jour
git-submodules-moved = sur un autre commit
git-submodules-download = Télécharger
git-submodules-back = Remettre
git-submodules-all = Tout mettre à jour
git-submodules-updated = Sous-modules à jour
git-submodules-backTitle = Quitter le commit actuel ?
git-submodules-backConfirm = Remettre
git-submodules-backWhat = Un sous-module est sur un autre commit que celui demandé par ce dépôt. Il y revient ; les commits faits là sur aucune branche peuvent être perdus.
git-desktop-wiki = Wiki
git-history-chosenBranches = Choisir…
git-history-firstParent = Ligne principale seulement, sans les commits fusionnés
git-graph-title = Branches du graphe
git-graph-search = Rechercher une branche
git-graph-change = Changer
git-graph-show = { $count ->
        [one] Afficher { $count } branche
       *[other] Afficher { $count } branches
    }
git-graph-tooMany = { $count } branches au plus.
git-history-explain = Résumer avec Gemini
