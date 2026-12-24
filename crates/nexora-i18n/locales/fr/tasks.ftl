tasks-label = Tâches
tasks-count =
    { $count ->
        [one] { $count } tâche
       *[other] { $count } tâches
    }
tasks-new = Nouvelle tâche
tasks-create = Créer
tasks-created = Tâche créée
tasks-quickPlaceholder = Nouvelle tâche : !haute #étiquette @projet demain
tasks-quickHelp = Ajoutez une priorité avec !, une étiquette avec #, un projet avec @, et finissez par un jour.
tasks-quickNoProject = Aucun projet « { $name } »
tasks-title = Titre
tasks-description = Description
tasks-descriptionHint = Le Markdown est accepté
tasks-edit = Modifier
tasks-add = Ajouter
tasks-save = Enregistrer
tasks-undo = Annuler
tasks-open = Ouvrir
tasks-actions = Actions
tasks-cell = { $name } : { $value }
tasks-finish = Terminer
tasks-finishNamed = Terminer « { $title } »
tasks-reopen = Rouvrir
tasks-reopenNamed = Rouvrir « { $title } »
tasks-changeStatus = Changer le statut…
tasks-changePriority = Changer la priorité…
tasks-changeDue = Changer l’échéance…
tasks-delete = Supprimer
tasks-deleted =
    { $count ->
        [one] Tâche mise à la corbeille
       *[other] { $count } tâches mises à la corbeille
    }
tasks-closeDetail = Fermer la tâche
tasks-start = Début
tasks-noProject = Aucun projet
tasks-unknownProject = un projet retiré

tasks-columns-done = Terminée
tasks-columns-status = Statut
tasks-columns-priority = Priorité
tasks-columns-due = Échéance
tasks-columns-project = Projet
tasks-columns-tags = Étiquettes

tasks-status-backlog = En réserve
tasks-status-todo = À faire
tasks-status-in_progress = En cours
tasks-status-review = À relire
tasks-status-done = Terminée

tasks-priority-none = Aucune
tasks-priority-low = Basse
tasks-priority-medium = Moyenne
tasks-priority-high = Haute
tasks-priority-urgent = Urgente

tasks-day-yesterday = Hier
tasks-day-today = Aujourd’hui
tasks-day-tomorrow = Demain

tasks-repeat = Répétition
tasks-repeatUntil = Jusqu’au
tasks-repeatHelp = Terminer cette tâche crée la suivante.
tasks-repeat-never = Jamais
tasks-repeat-daily = Tous les jours
tasks-repeat-weekdays = Du lundi au vendredi
tasks-repeat-weekly = Toutes les semaines
tasks-repeat-biweekly = Toutes les 2 semaines
tasks-repeat-monthly = Tous les mois
tasks-repeat-quarterly = Tous les 3 mois
tasks-repeat-yearly = Tous les ans
tasks-repeat-custom = Personnalisée

tasks-addTag = Ajouter une étiquette
tasks-newTag = Nouvelle étiquette
tasks-tagName = Nom de l’étiquette
tasks-subtasks = Sous-tâches
tasks-newSubtask = Ajouter une sous-tâche

tasks-history = Historique
tasks-historyAll = Tout afficher
tasks-event-created = Créée
tasks-event-status = Statut : { $new }
tasks-event-priority = Priorité : { $new }
tasks-event-due = Échéance : { $new }
tasks-event-title = Renommée, avant « { $old } »
tasks-event-project = Projet : { $new }

tasks-search = Rechercher une tâche
tasks-views = Vues
tasks-saveView = Enregistrer cette vue
tasks-saveViewDescription = Garde les filtres, l’ordre et le groupement sous un nom.
tasks-viewName = Nom de la vue
tasks-deleteView = Supprimer une vue
tasks-filters = Filtres
tasks-clearFilters = Effacer les filtres
tasks-showDone = Voir les terminées
tasks-hideDone = Masquer les terminées
tasks-selected =
    { $count ->
        [one] { $count } tâche sélectionnée
       *[other] { $count } tâches sélectionnées
    }
tasks-clearSelection = Désélectionner

tasks-due-any = Toutes les tâches
tasks-due-late = En retard
tasks-due-today = Aujourd’hui et en retard
tasks-due-week = 7 prochains jours
tasks-due-never = Sans échéance

tasks-pick-today = Aujourd’hui
tasks-pick-tomorrow = Demain
tasks-pick-inThreeDays = Dans 3 jours
tasks-pick-nextWeek = Dans une semaine
tasks-pick-other = Un autre jour…
tasks-pick-none = Sans échéance

tasks-sort = Ordre
tasks-sort-manual = Ordre manuel
tasks-sort-priority = Priorité
tasks-sort-due = Échéance
tasks-sort-title = Titre
tasks-sort-created = Plus récentes

tasks-group = Groupement
tasks-group-none = Sans groupe
tasks-group-status = Par statut
tasks-group-project = Par projet
tasks-group-priority = Par priorité
tasks-group-due = Par échéance

tasks-bucket-late = En retard
tasks-bucket-today = Aujourd’hui
tasks-bucket-week = 7 prochains jours
tasks-bucket-later = Plus tard
tasks-bucket-never = Sans échéance

tasks-empty = Aucune tâche pour l’instant
tasks-emptyDescription = Écrivez un titre au-dessus et appuyez sur Entrée.
tasks-noResult = Aucune tâche ne correspond
tasks-allDone = Tout est terminé
tasks-allDoneDescription = Les tâches terminées sont masquées.

tasks-trash = Corbeille
tasks-trashBack = Retour aux tâches
tasks-trashHelp = Les tâches sont supprimées définitivement après { $days } jours.
tasks-trashEmpty = La corbeille est vide
tasks-restore = Restaurer
tasks-emptyTrash = Vider la corbeille
tasks-emptyTrashTitle = Vider la corbeille ?
tasks-emptyTrashDescription =
    { $count ->
        [one] { $count } tâche est supprimée définitivement.
       *[other] { $count } tâches sont supprimées définitivement.
    }

tasks-mode = Affichage
tasks-mode-list = Liste
tasks-mode-board = Tableau
tasks-mode-calendar = Calendrier
tasks-more = { $count } de plus
tasks-limit = Tâches dans cette colonne
tasks-limitOf = Limite de « { $name } »
tasks-limit-none = Sans limite
tasks-limit-count = { $count } au plus
tasks-previous = Précédent
tasks-next = Suivant
tasks-span = Période
tasks-span-month = Mois
tasks-span-week = Semaine
tasks-links = Liens
tasks-linkAdd = Lier…
tasks-linkTitle = Lier la tâche
tasks-linkSearch = Rechercher une note, une issue, une pull request ou un commit
tasks-linkNone = Aucun résultat
tasks-linkRemove = Retirer le lien vers { $title }
tasks-linkNoProject = Le projet de ce commit n’est plus dans NEXORA
tasks-fromThis = Créer une tâche
tasks-alreadyLinked = Une tâche y est déjà liée
tasks-showTask = Voir la tâche
