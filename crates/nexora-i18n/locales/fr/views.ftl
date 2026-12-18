# Generated from the ICU catalogue of the Go version by `cargo xtask i18n-convert`.

views-dashboard-commit = Commit
views-dashboard-description = Vue d'ensemble de votre espace de travail
views-dashboard-platform = Plateforme
views-dashboard-version = Version
views-dashboard-activity-mine = Mes commits
views-dashboard-add = Ajouter un widget
views-dashboard-attention-ahead =
    { $count ->
        [one] { $count } commit à pousser
       *[other] { $count } commits à pousser
    }
views-dashboard-attention-behind =
    { $count ->
        [one] { $count } commit à récupérer
       *[other] { $count } commits à récupérer
    }
views-dashboard-attention-changes =
    { $count ->
        [one] { $count } modification
       *[other] { $count } modifications
    }
views-dashboard-attention-conflicts =
    { $count ->
        [one] { $count } conflit
       *[other] { $count } conflits
    }
views-dashboard-customize = Personnaliser
views-dashboard-discovery-cancelled = La dernière recherche a été arrêtée
views-dashboard-discovery-completed =
    { $count ->
        [one] Dernière recherche : { $count } dépôt trouvé
       *[other] Dernière recherche : { $count } dépôts trouvés
    }
views-dashboard-discovery-failed = La dernière recherche a échoué
views-dashboard-discovery-never = Aucune recherche de projets pour l'instant
views-dashboard-discovery-new =
    { $count ->
        [one] { $count } nouveau projet
       *[other] { $count } nouveaux projets
    }
views-dashboard-discovery-rescan = Relancer la recherche
views-dashboard-discovery-running =
    { $count ->
        [one] Recherche en cours… { $count } dépôt trouvé
       *[other] Recherche en cours… { $count } dépôts trouvés
    }
views-dashboard-done = Terminé
views-dashboard-editHint = Faites glisser un widget par sa poignée pour le déplacer, ou placez le focus sur la poignée et utilisez les flèches.
views-dashboard-empty-favorites = Aucun projet favori
views-dashboard-empty-favoritesHint = Épinglez un projet depuis la vue Projets pour le retrouver ici.
views-dashboard-empty-gitActivity = Aucun commit pour l'instant
views-dashboard-empty-gitAttention = Tout est à jour
views-dashboard-empty-gitAttentionHint = Aucun conflit, aucune modification ni aucun commit en attente.
views-dashboard-empty-myActivity = Aucun de vos commits trouvé
views-dashboard-empty-recentProjects = Aucun projet ouvert pour l'instant
views-dashboard-empty-recentlyModified = Aucune modification récente détectée
views-dashboard-empty-shortcuts = Aucun raccourci
views-dashboard-empty-shortcutsHint = Ajoutez un projet, une commande enregistrée ou une vue avec le bouton +.
views-dashboard-empty-terminals = Aucun terminal ouvert
views-dashboard-empty-terminalsHint = Ouvrez-en un depuis un projet ou la vue Terminaux.
views-dashboard-emptyDescription = Choisissez Personnaliser, puis Ajouter un widget.
views-dashboard-emptyTitle = Le tableau de bord est vide
views-dashboard-loadError = Impossible de charger le tableau de bord
views-dashboard-move = Déplacer { $widget }
views-dashboard-narrower = Plus étroit
views-dashboard-openInEditor = Ouvrir dans l'éditeur
views-dashboard-openTerminal = Ouvrir un terminal
views-dashboard-remove = Retirer le widget
views-dashboard-reset = Réinitialiser
views-dashboard-seeAll = Tout voir
views-dashboard-shorter = Moins haut
views-dashboard-shortcuts-add = Ajouter un raccourci
views-dashboard-shortcuts-commands = Commandes enregistrées
views-dashboard-shortcuts-projects = Projets
views-dashboard-shortcuts-remove = Retirer le raccourci
views-dashboard-shortcuts-views = Vues
views-dashboard-taller = Plus haut
views-dashboard-terminal-exited = Terminé ({ $code })
views-dashboard-terminal-idle = Inactif
views-dashboard-terminal-running = { $program }
views-dashboard-wider = Plus large
views-dashboard-widgets-build = Cette version
views-dashboard-widgets-discovery = Recherche de projets
views-dashboard-widgets-favorites = Favoris
views-dashboard-widgets-gettingStarted = Pour commencer
views-dashboard-widgets-gitActivity = Activité Git récente
views-dashboard-widgets-gitAttention = À traiter
views-dashboard-widgets-recentProjects = Projets récents
views-dashboard-widgets-recentlyModified = Modifiés récemment
views-dashboard-widgets-shortcuts = Raccourcis
views-dashboard-widgets-terminals = Terminaux actifs
views-module-notAvailable = { $module } n'est pas encore disponible
views-module-notAvailableDescription = Ce module est prévu dans une prochaine version de NEXORA.
views-project-about = À propos
views-project-activity = Activité récente
views-project-activityKinds-commit = Commit { $subject }
views-project-activityKinds-opened =
    { $target ->
         [editor] Ouvert dans { $editor }
        *[other] Affiché dans l'explorateur de fichiers
    }
views-project-activityKinds-terminal = Terminal ouvert
views-project-ahead =
    { $count ->
         [one] { $count } commit en avance
        *[other] { $count } commits en avance
    }
views-project-behind =
    { $count ->
         [one] { $count } commit en retard
        *[other] { $count } commits en retard
    }
views-project-commands = Commandes
views-project-commandsHint = Enregistrez des commandes dans l'onglet Terminaux pour les lancer d'ici.
views-project-copyPath = Copier le chemin
views-project-files = Fichiers
views-project-git = Git
views-project-github = GitHub
views-project-language = Langage principal : { $language }
views-project-noActivity = Rien pour l'instant.
views-project-noDescription = Aucune description. Ajoutez-en une dans l'onglet Paramètres.
views-project-noTechnology = Aucune technologie détectée.
views-project-notFound = Projet introuvable
views-project-notGit = Ce dossier n'est pas un dépôt Git.
views-project-notes = Notes
views-project-openOnGitHub = Ouvrir sur GitHub
views-project-overview = Vue d'ensemble
views-project-pathCopied = Chemin copié
views-project-sections = Sections du projet
views-project-settings-addTag = Ajouter un tag
views-project-settings-color = Couleur
views-project-settings-description = Description
views-project-settings-editor = Éditeur
views-project-settings-editorDefault = Éditeur par défaut
views-project-settings-more = Profils de terminal, commandes enregistrées et variables d'environnement
views-project-settings-moreSoon = Arrivent dans une prochaine version.
views-project-settings-name = Nom affiché
views-project-settings-nameDescription = Le dossier reste { $folder }. Laissez vide pour afficher le nom du dossier.
views-project-settings-notes = Notes courtes
views-project-settings-notesDescription = Affichées dans la vue d'ensemble : commandes à retenir, liens, rappels.
views-project-settings-removeTag = Retirer le tag { $tag }
views-project-settings-removeTitle = Retirer de NEXORA
views-project-settings-reset = Annuler les modifications
views-project-settings-save = Enregistrer
views-project-settings-saved = Projet enregistré
views-project-settings-status = Statut
views-project-settings-statusDescription = Les projets archivés quittent la liste par défaut mais restent trouvables ; les projets masqués n'apparaissent que dans la vue Masqués.
views-project-settings-tags = Tags
views-project-soon-files = Parcourir et prévisualiser les fichiers du projet, puis les ouvrir dans votre éditeur.
views-project-soon-git = Modifications, commits, branches et historique du dépôt, sans quitter NEXORA.
views-project-soon-github = Pull requests, issues, Actions et releases du dépôt GitHub.
views-project-soon-notes = Des notes en Markdown liées au projet.
views-project-soon-tasks = Les tâches du projet, en liste ou en tableau.
views-project-soonShort = { $module } arrive dans une prochaine version.
views-project-soonTitle = { $module } : bientôt disponible
views-project-tabs-files = Fichiers
views-project-tabs-git = Git
views-project-tabs-github = GitHub
views-project-tabs-notes = Notes
views-project-tabs-overview = Vue d'ensemble
views-project-tabs-settings = Paramètres
views-project-tabs-tasks = Tâches
views-project-tabs-terminals = Terminaux
views-project-tasks = Tâches
views-project-technologies = Technologies
views-project-terminals = Terminaux
