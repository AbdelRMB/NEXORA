kubernetes-context = Contexte
kubernetes-choose = Choisissez un contexte
kubernetes-chooseHint = NEXORA ne contacte un cluster qu’une fois son contexte choisi.
kubernetes-current = { $name } (actuel)
kubernetes-readOnly = Lecture seule, avec kubectl
kubernetes-refresh = Actualiser
kubernetes-again = Réessayer
kubernetes-search = Filtrer les pods
kubernetes-pods = Pods
kubernetes-noPod = Aucun pod
kubernetes-noMatch = Aucun pod ne correspond
kubernetes-noContext = Aucun contexte
kubernetes-noContextHint = Ajoutez un cluster à la configuration de kubectl, puis revenez sur cette page.
kubernetes-oneNamespace = Vous ne pouvez pas lister tous les namespaces : voici les pods de celui du contexte.
kubernetes-more =
    { $count ->
        [one] { $count } autre pod : filtrez pour le trouver.
       *[other] { $count } autres pods : filtrez pour les trouver.
    }
kubernetes-restarts =
    { $count ->
        [one] { $count } redémarrage
       *[other] { $count } redémarrages
    }
kubernetes-health-failing = En échec
kubernetes-health-starting = Démarre
kubernetes-health-stopping = S’arrête
kubernetes-health-running = En marche
kubernetes-health-done = Terminé
kubernetes-logs = Journaux
kubernetes-logsBefore = Journaux d’avant le dernier redémarrage
kubernetes-logsOf = Journaux de { $name }
kubernetes-logsBeforeOf = Journaux de { $name } avant son dernier redémarrage
kubernetes-logsAgain = Relire les journaux
kubernetes-logsClose = Fermer les journaux
kubernetes-logsEmpty = Ce pod n’a rien écrit.
