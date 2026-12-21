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
