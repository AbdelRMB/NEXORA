discovery-exclusions-add = Ajouter
discovery-exclusions-added = Exclusion ajoutée
discovery-exclusions-builtIn =
    { $count ->
         [one] { $count } exclusion par défaut
        *[other] { $count } exclusions par défaut
    }
discovery-exclusions-everywhere = S'applique partout.
discovery-exclusions-everywhereAction = Partout
discovery-exclusions-excludedBy = Ignoré : { $kind } « { $pattern } ».
discovery-exclusions-kind = Type
discovery-exclusions-kinds-buildOutput = Sortie de build dans un projet
discovery-exclusions-kinds-glob = Motif
discovery-exclusions-kinds-name = Nom de dossier
discovery-exclusions-kinds-path = Dossier
discovery-exclusions-kinds-suffix = Fin de chemin
discovery-exclusions-limit = Limiter à un dossier…
discovery-exclusions-noUserRules = Vous n'avez encore rien exclu.
discovery-exclusions-notExcluded = Non ignoré.
discovery-exclusions-off =
    { $count ->
         [one] { $count } désactivée
        *[other] { $count } désactivées
    }
discovery-exclusions-onlyIn = Seulement dans { $path }
discovery-exclusions-pathDialog = Choisir le dossier à exclure
discovery-exclusions-pattern = Dossier ou motif
discovery-exclusions-placeholders-glob = **/ancien-*
discovery-exclusions-placeholders-name = sauvegarde
discovery-exclusions-placeholders-path = C:\Archives
discovery-exclusions-remove = Retirer l'exclusion { $pattern }
discovery-exclusions-scopeDialog = Choisir le dossier où s'applique la règle
discovery-exclusions-system = Système
discovery-exclusions-systemConfirm = Chercher dedans
discovery-exclusions-systemTitle = Chercher dans un dossier système ?
discovery-exclusions-systemWarning = Les dossiers système contiennent des milliers de fichiers et aucun projet : la recherche devient bien plus longue.
discovery-exclusions-test = Ce dossier serait-il ignoré ?
discovery-exclusions-testAction = Vérifier
discovery-exclusions-testPlaceholder = C:\code\mon-projet
discovery-exclusions-toggle = Appliquer { $pattern }
discovery-hidden-forgotten = Le dossier n'existe plus : il n'est plus masqué
discovery-hidden-none = Aucun projet masqué.
discovery-hidden-restore = Afficher de nouveau
discovery-hidden-restored = Le projet est de retour dans la liste
discovery-settings-addRoot = Ajouter un dossier
discovery-settings-background = Travail en arrière-plan
discovery-settings-backgroundDescription = Vérifications qui tiennent la liste à jour pendant que NEXORA est ouvert. 0 désactive une vérification.
discovery-settings-concurrency = Dossiers lus en même temps par disque
discovery-settings-concurrencyDescription = 0 s'adapte au disque (SSD ou disque dur).
discovery-settings-exclusions = Exclusions
discovery-settings-exclusionsDescription = Dossiers ignorés par la recherche. Les projets déjà trouvés dedans restent dans la liste.
discovery-settings-followSymlinks = Suivre les liens et les jonctions
discovery-settings-followSymlinksDescription = Les boucles sont détectées.
discovery-settings-hidden = Projets masqués
discovery-settings-hiddenDescription = Projets masqués avec « Masquer dans NEXORA » : la recherche ne les ajoute plus.
discovery-settings-includeBare = Dépôts nus (bare)
discovery-settings-maxDepth = Profondeur maximale
discovery-settings-mode = Où chercher
discovery-settings-modes-full_computer = Tout l'ordinateur
discovery-settings-modes-selected_roots = Dossiers choisis
discovery-settings-nested = Dépôts à l'intérieur d'autres dépôts
discovery-settings-nestedDescription = Chercher aussi dans les dépôts trouvés (plus lent).
discovery-settings-noRoots = Aucun dossier choisi pour l'instant.
discovery-settings-options = Options
discovery-settings-pauseOnBattery = Mettre en pause une recherche sur batterie
discovery-settings-removeRoot = Retirer { $path }
discovery-settings-rescanInterval = Rechercher à nouveau dans tout l'ordinateur toutes les (heures)
discovery-settings-rescanIntervalDescription = Une recherche a déjà lieu à chaque lancement de NEXORA.
discovery-settings-rescanOnPower = Seulement sur secteur
discovery-settings-rescanWhenIdle = Seulement pendant mon absence (5 minutes sans saisie)
discovery-settings-reset = Réinitialiser les réglages de recherche
discovery-settings-resetDescription = Les options et le travail en arrière-plan reprennent leurs valeurs par défaut. Les exclusions, les dossiers choisis et les projets masqués sont conservés.
discovery-settings-resetTitle = Réinitialiser les réglages de recherche ?
discovery-settings-scanNow = Parcourir { $path } maintenant
discovery-settings-search = Recherche des projets
discovery-settings-searchDescription = NEXORA recherche les dépôts GitHub de l'ordinateur à chaque lancement, sans ouvrir ni modifier aucun fichier.
discovery-settings-submodulesAsProjects = Sous-modules comme projets à part
discovery-settings-submodulesAsProjectsDescription = Par défaut, les sous-modules sont comptés sous leur dépôt.
discovery-settings-throttleWhenBusy = Ralentir une recherche quand l'ordinateur est occupé
discovery-settings-throttleWhenBusyDescription = Quand vous travaillez et que les processeurs sont chargés.
discovery-settings-verifyInterval = Vérifier les projets connus toutes les (minutes)
discovery-settings-verifyIntervalDescription = Repère les dossiers déplacés ou supprimés et les changements de branche, sans parcourir les disques.
discovery-settings-watchLimit = Dépôts suivis en direct
discovery-settings-watchLimitDescription = Dépôts favoris et ouverts récemment : leur statut Git se met à jour dès qu'ils changent.
discovery-tags-color = Couleur
discovery-tags-delete = Supprimer { $name }
discovery-tags-deleteConfirm = Supprimer
discovery-tags-deleteConsequence =
    { $count ->
         [0] Aucun projet ne l'a.
         [one] Il est retiré de { $count } projet.
        *[other] Il est retiré de { $count } projets.
    }
discovery-tags-deleteTitle = Supprimer le tag { $name } ?
discovery-tags-description = Renommer, recolorer, fusionner ou supprimer un tag pour tous les projets.
discovery-tags-edit = Modifier { $name }
discovery-tags-editTitle = Modifier le tag { $name }
discovery-tags-merge = Fusionner { $name } dans un autre tag
discovery-tags-mergeConfirm = Fusionner
discovery-tags-mergeDescription = Ses projets reçoivent l'autre tag, puis il est supprimé.
discovery-tags-mergeInto = Dans
discovery-tags-mergeTitle = Fusionner { $name }
discovery-tags-name = Nom
discovery-tags-none = Aucun tag pour l'instant. Ajoutez-en depuis le menu d'un projet.
discovery-tags-projects =
    { $count ->
         [one] { $count } projet
        *[other] { $count } projets
    }
discovery-tags-save = Enregistrer
discovery-tags-title = Tags
discovery-volumes-absent = Non connecté
discovery-volumes-fixed = Interne
discovery-volumes-network = Réseau
discovery-volumes-optical = Optique
discovery-volumes-ram = Disque RAM
discovery-volumes-removable = Amovible
discovery-volumes-space = { $free } libres sur { $total }
discovery-volumes-unknown = Autre
discovery-volumes-wsl = Linux : { $name }
discovery-volumes-wslBadge = WSL
discovery-volumes-wslDescription = Cherche dans { $path } uniquement. Lire les fichiers Linux depuis Windows est lent et démarre la distribution.
