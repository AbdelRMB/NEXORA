# Notifications produites à partir des événements de l'application.

notifications-actions-git = Ouvrir Git
notifications-actions-github = Ouvrir les paramètres
notifications-actions-projects = Voir les projets
notifications-actions-terminal = Afficher le terminal
notifications-discovery-denied =
    { $count ->
        [one] La recherche n'a pas pu ouvrir { $count } dossier
       *[other] La recherche n'a pas pu ouvrir { $count } dossiers
    }
notifications-discovery-failed = La recherche de projets a échoué
notifications-discovery-new =
    { $count ->
        [one] { $count } nouveau projet trouvé
       *[other] { $count } nouveaux projets trouvés
    }
notifications-git-committed = Commit enregistré dans { $project }
notifications-git-committedMany = { $count } commits enregistrés
notifications-git-conflicts =
    { $count ->
        [one] { $project } : { $count } fichier en conflit
       *[other] { $project } : { $count } fichiers en conflit
    }
notifications-git-failed = Échec du { $operation } dans { $project }
notifications-git-fetched = Fetch terminé dans { $project }
notifications-git-fetchedMany = { $count } fetch terminés
notifications-git-pulled = Pull terminé dans { $project }
notifications-git-pulledMany = { $count } pulls terminés
notifications-git-pushed = Push terminé dans { $project }
notifications-git-pushedMany = { $count } push terminés
notifications-github-expired = Connexion GitHub expirée
notifications-github-expiredDescription = Reconnectez-vous pour voir vos dépôts et vos workflows.
notifications-github-quota = Quota de requêtes GitHub presque épuisé
notifications-github-quotaDescription = Les données sont actualisées moins souvent jusqu'au renouvellement du quota.
notifications-terminal-done = { $command } terminé
notifications-terminal-failed = { $command } a échoué (code { $code })
notifications-actions-runs = Voir les exécutions
notifications-github-runPassed = { $workflow } a réussi dans { $project }
notifications-github-runFailed = { $workflow } a échoué dans { $project }
notifications-github-runWaits = { $workflow } attend une approbation dans { $project }
notifications-github-runBranch = Branche { $branch }
notifications-actions-task = Ouvrir la tâche
notifications-actions-tasks = Voir les tâches
notifications-tasks-late = « { $title } » est en retard
notifications-tasks-lateMany = { $count } tâches sont en retard
notifications-tasks-today = « { $title } » est à finir aujourd’hui
notifications-tasks-todayMany = { $count } tâches sont à finir aujourd’hui
notifications-tasks-tomorrow = « { $title } » est à finir demain
notifications-tasks-tomorrowMany = { $count } tâches sont à finir demain
notifications-categories-discovery = Recherche de projets
notifications-categories-git = Git
notifications-categories-github = GitHub
notifications-categories-tasks = Tâches
notifications-categories-extensions = Extensions
notifications-extensions-said = { $text }
notifications-extensions-from = De l’extension { $name }
notifications-categories-terminal = Terminaux
notifications-center-all = Toutes
notifications-center-delete = Retirer
notifications-center-empty = Aucune notification
notifications-center-markRead = Marquer comme lue
notifications-center-markUnread = Marquer comme non lue
notifications-center-quiet = Ne pas déranger
notifications-center-quietOff = Les notifications s’affichent à nouveau
notifications-center-quietOn = Ne pas déranger : les notifications vont seulement dans le centre de notifications
notifications-center-readAll = Tout marquer comme lu
notifications-center-settings = Réglages des notifications
notifications-center-title = Notifications
notifications-center-today = Aujourd’hui
notifications-center-unread = Non lues
notifications-center-yesterday = Hier
notifications-center-export = Exporter dans un fichier CSV
notifications-center-exported =
    { $count ->
        [one] { $count } notification exportée
       *[other] { $count } notifications exportées
    }
notifications-export-date = Date
notifications-export-category = Catégorie
notifications-export-title = Notification
notifications-export-details = Détails
notifications-actions-pull = Voir la pull request
notifications-actions-pulls = Voir mes pull requests
notifications-github-reviewAsked = Votre revue est demandée sur { $pull }
notifications-github-approved = { $name } a approuvé { $pull }
notifications-github-changesAsked = { $name } demande des changements sur { $pull }
notifications-github-commented = { $name } a commenté { $pull }
notifications-github-checksPassed = Les checks de { $pull } ont réussi
notifications-github-checksFailed = Un check de { $pull } a échoué
notifications-github-pullTitle = { $title }
notifications-actions-storage = Ouvrir Stockage
notifications-actions-updates = Voir la mise à jour
notifications-categories-system = NEXORA
notifications-system-backupFailed = La sauvegarde quotidienne de NEXORA a échoué
notifications-system-diskLow = Le disque est presque plein
notifications-system-diskLowDescription = Il reste moins de 1 Go sur le disque où NEXORA garde ses données. Libérez de la place pour ne rien perdre.
notifications-system-update = La version { $version } de NEXORA est prête à être installée
notifications-system-updateDescription = Installez-la depuis Paramètres › Mises à jour quand cela vous convient.
