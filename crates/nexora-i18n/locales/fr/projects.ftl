projects-actions = Actions pour { $name }
projects-add-action = Ajouter un dossier
projects-add-dialogTitle = Choisir un dossier de projet
projects-add-done = Dossier ajouté à vos projets
projects-bulk-actions = Actions
projects-bulk-clear = Effacer la sélection
projects-bulk-label = Projets sélectionnés
projects-bulk-selected =
    { $count ->
         [one] { $count } projet sélectionné
        *[other] { $count } projets sélectionnés
    }
projects-clones =
    { $count ->
         [one] { $count } clone
        *[other] { $count } clones
    }
projects-columns-actions = Actions
projects-columns-branch = Branche
projects-columns-favorite = Favori
projects-columns-git = Git
projects-columns-github = GitHub
projects-columns-language = Langage
projects-columns-name = Nom
projects-columns-opened = Ouvert
projects-columns-path = Emplacement
projects-columns-tags = Étiquettes
projects-count =
    { $count ->
         [one] { $count } projet
        *[other] { $count } projets
    }
projects-countFiltered =
    { $count ->
         [one] { $count } projet trouvé
        *[other] { $count } projets trouvés
    }
projects-delete-action = Supprimer de cet ordinateur…
projects-delete-confirm = Supprimer
projects-delete-done = { $name } envoyé dans la Corbeille
projects-delete-github = Le dépôt sur GitHub et les autres clones ne sont pas touchés.
projects-delete-localWork = Les commits non poussés, les modifications non commitées et les fichiers ignorés (.env…) de cette copie sont supprimés avec elle.
projects-delete-recycleBin = Le dossier est envoyé dans la Corbeille : vous pouvez le restaurer tant qu'elle n'est pas vidée. S'il est trop volumineux pour la Corbeille, Windows demande avant de le supprimer définitivement.
projects-delete-title = Supprimer { $name } de cet ordinateur ?
projects-description = Dépôts GitHub de cet ordinateur, recherchés à chaque lancement, et les dossiers que vous ajoutez
projects-empty = Aucun projet GitHub trouvé
projects-emptyDescription = NEXORA recherche les dépôts GitHub de cet ordinateur à chaque lancement. Utilisez Rafraîchir pour relancer la recherche, ou ajoutez un dossier à la main.
projects-emptyScanning = Recherche de vos projets GitHub…
projects-emptyView-archived = Aucun projet archivé
projects-emptyView-hidden = Aucun projet masqué
projects-emptyView-missing = Aucun projet disparu
projects-exclude-action = Exclure ce dossier des analyses
projects-exclude-done = Dossier exclu des prochaines analyses
projects-favorite-add = Épingler { $name } dans la barre latérale
projects-favorite-remove = Désépingler { $name } de la barre latérale
projects-favoriteAction-add = Ajouter aux favoris
projects-favoriteAction-remove = Retirer des favoris
projects-favorites-title = Favoris
projects-filters-clear = Effacer les filtres
projects-filters-favorites = Favoris
projects-filters-git = État Git
projects-filters-github = GitHub
projects-filters-github_no = Pas sur GitHub
projects-filters-github_yes = Sur GitHub
projects-filters-label = Filtres
projects-filters-languages = Langages
projects-filters-recent = Ouverts ces 7 derniers jours
projects-filters-tags = Tags
projects-filters-technologies = Technologies
projects-filters-view = Projets à afficher
projects-filters-volumes = Disques
projects-git-clean = Propre
projects-git-detached = HEAD détaché
projects-git-noUpstream = Aucune branche upstream.
projects-git-summary =
    { $conflicts ->
         [0] {""}
         [one] { $conflicts } conflit,{" "}
        *[other] { $conflicts } conflits,{" "}
    }{ $staged ->
         [one] { $staged } indexé
        *[other] { $staged } indexés
    }, { $modified ->
         [one] { $modified } modifié
        *[other] { $modified } modifiés
    }, { $untracked ->
         [one] { $untracked } non suivi
        *[other] { $untracked } non suivis
    }.
projects-git-sync =
    { $ahead ->
         [one] { $ahead } commit en avance
        *[other] { $ahead } commits en avance
    }, { $behind ->
         [one] { $behind } en retard
        *[other] { $behind } en retard
    }.
projects-git-unavailable = Indisponible
projects-git-unknown = Pas encore lu
projects-gitFilter-ahead = En avance
projects-gitFilter-behind = En retard
projects-gitFilter-clean = Propres
projects-gitFilter-conflicts = Conflits
projects-gitFilter-modified = Modifiés
projects-gitOverview = Dépôts Git
projects-goTo-label = Aller à un projet
projects-goTo-placeholder = Nom ou dossier du projet
projects-group-header = { $name } · { $count }
projects-group-label = Regrouper par
projects-group-language = Langage
projects-group-none = Aucun regroupement
projects-group-none_value = Aucun
projects-group-owner = Propriétaire GitHub
projects-group-parent = Dossier parent
projects-group-status = Statut
projects-group-tag = Tag
projects-group-volume = Disque
projects-label = Projets GitHub
projects-layout-grid = Cartes
projects-layout-label = Affichage
projects-layout-list = Liste
projects-locate-action = Retrouver le dossier…
projects-locate-dialog = Où se trouve { $name } maintenant ?
projects-locate-done = Projet retrouvé
projects-manual = Ajouté à la main
projects-moved-no = Non, autre projet
projects-moved-paths = Le même dépôt est maintenant dans { $new }, et { $old } n'existe plus. Ses tâches, notes et terminaux le suivront.
projects-moved-title = { $name } a-t-il été déplacé ?
projects-moved-yes = Oui, le relier
projects-noResult = Aucun projet ne correspond
projects-noResultDescription = Modifiez la recherche ou les filtres.
projects-notOnGitHub = Hors GitHub
projects-move-action = Déplacer dans le dossier des dépôts…
projects-move-close = Fermez d'abord les terminaux et les programmes qui l'utilisent : Windows refuse de déplacer un dossier en cours d'utilisation.
projects-move-confirm = Déplacer
projects-move-copied = { $done } sur { $total } · { $percent } %
projects-move-finishing = Copie terminée, fin du déplacement…
projects-move-preparing = Préparation du déplacement…
projects-move-running = Déplacement de { $name }
projects-move-runningMany = Déplacement de { $name } ({ $index } sur { $count })
projects-move-done = { $count ->
    [one] Projet déplacé
   *[other] { $count } projets déplacés
}
projects-move-left = { $count ->
    [one] La copie est complète, mais l'original n'a pas pu aller à la corbeille : supprimez-le vous-même.
   *[other] Les copies sont complètes, mais { $count } originaux n'ont pas pu aller à la corbeille : supprimez-les vous-même.
}
projects-move-links = Tags, notes et historique dans NEXORA restent liés au projet. Les raccourcis vers l'ancien dossier ne marcheront plus.
projects-move-otherDrive = Depuis un autre disque, le dossier est copié, puis l'original va à la corbeille.
projects-move-titleMany = Déplacer { $count } projets ?
projects-move-titleOne = Déplacer { $name } ?
projects-move-to = Vers { $folder }
projects-open-explorer = Afficher dans l'explorateur de fichiers
projects-refresh = Rafraîchir
projects-refreshing = Recherche…
projects-remove-action =
    { $count ->
         [one] Retirer de NEXORA…
        *[other] Retirer { $count } projets de NEXORA…
    }
projects-remove-confirm = Retirer
projects-remove-content =
    { $count ->
         [one] Mettre aussi ses tâches et ses notes dans la corbeille
        *[other] Mettre aussi leurs tâches et leurs notes dans la corbeille
    }
projects-remove-description =
    { $count ->
         [one] NEXORA l'oublie, avec ses tags et son état.
        *[other] NEXORA les oublie, avec leurs tags et leur état.
    }
projects-remove-done =
    { $count ->
         [one] Projet retiré de NEXORA
        *[other] { $count } projets retirés de NEXORA
    }
projects-remove-files = Les fichiers sur le disque ne seront pas touchés.
projects-remove-forget =
    { $count ->
         [one] Ne plus le détecter
        *[other] Ne plus les détecter
    }
projects-remove-later = Ce qui est encore détecté revient à la prochaine recherche. Les dossiers masqués se réaffichent dans Paramètres › Projets.
projects-remove-titleMany = Retirer { $count } projets de NEXORA ?
projects-remove-titleOne = Retirer { $name } de NEXORA ?
projects-scanning = Recherche des projets GitHub… { $folders } dossiers lus
projects-sort-ascending = Ordre croissant
projects-sort-descending = Ordre décroissant
projects-sort-discovered = Date de découverte
projects-sort-git = État Git
projects-sort-label = Trier par
projects-sort-language = Langage
projects-sort-modified = Dernière modification
projects-sort-name = Nom
projects-sort-opened = Dernière ouverture
projects-status-active = Actif
projects-status-archived = Archivé
projects-status-hidden = Masqué
projects-status-missing = Disparu
projects-status-volume_unavailable = Disque débranché
projects-statusAction-active = Restaurer
projects-statusAction-archived = Archiver
projects-statusAction-hidden = Masquer
projects-statusBar-idle = Projets à jour
projects-statusBar-open = Ouvrir les projets
projects-statusBar-running =
    Recherche des projets GitHub… { $found ->
         [one] { $found } trouvé
        *[other] { $found } trouvés
    }
projects-statusDone-active =
    { $count ->
         [one] Projet restauré
        *[other] { $count } projets restaurés
    }
projects-statusDone-archived =
    { $count ->
         [one] Projet archivé
        *[other] { $count } projets archivés
    }
projects-statusDone-hidden =
    { $count ->
         [one] Projet masqué
        *[other] { $count } projets masqués
    }
projects-submodules =
    { $count ->
         [one] { $count } sous-module
        *[other] { $count } sous-modules
    }
projects-tags-create = Créer
projects-tags-menu = Tags
projects-tags-name = Nom
projects-tags-new = Nouveau tag…
projects-tags-newTitle = Nouveau tag
projects-terminal-action = Ouvrir dans le terminal
projects-toolbar-search = Rechercher des projets
projects-views-archived = Archivés
projects-views-default = Projets
projects-views-delete = Supprimer une vue
projects-views-hidden = Masqués
projects-views-label = Vues
projects-views-missing = Disparus
projects-views-name = Nom
projects-views-save = Enregistrer cette vue…
projects-views-saveConfirm = Enregistrer
projects-views-saveDescription = Garde les filtres, le tri et le regroupement sous un nom.
projects-views-saveTitle = Enregistrer la vue
projects-workspace =
    Monorepo { $kind } · { $count ->
         [one] { $count } module
        *[other] { $count } modules
    }
projects-workspaces-menu = Workspaces
projects-workspaces-showAll = Voir tout
projects-workspaces-onlyWorkspace = Seulement ce workspace
projects-window-action = Ouvrir dans une nouvelle fenêtre
