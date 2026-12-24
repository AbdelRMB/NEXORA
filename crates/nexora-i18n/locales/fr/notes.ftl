notes-label = Notes
notes-count =
    { $count ->
        [one] { $count } note
       *[other] { $count } notes
    }
notes-search = Rechercher
notes-new = Nouvelle note
notes-untitled = Nouvelle note
notes-create = Créer
notes-add = Ajouter
notes-undo = Annuler
notes-back = Revenir à la liste
notes-actions = Actions
notes-all = Toutes les notes
notes-favorites = Favoris
notes-trash = Corbeille
notes-folders = Dossiers
notes-folder = Dossier
notes-folderActions = Actions du dossier
notes-newFolder = Nouveau dossier
notes-newSubfolder = Nouveau sous-dossier
notes-folderName = Nom du dossier
notes-rename = Renommer…
notes-renameFolder = Renommer le dossier
notes-renameConfirm = Renommer
notes-folderTaken = Un dossier porte déjà ce nom à cet endroit.
notes-move = Déplacer vers…
notes-noFolder = Aucun dossier
notes-deleteFolder = Supprimer le dossier
notes-deleteFolderTitle = Supprimer le dossier « { $name } » ?
notes-deleteFolderDescription =
    { $count ->
        [one] Sa note est gardée, sans dossier.
       *[other] Ses { $count } notes sont gardées, sans dossier.
    }
notes-deleteFolderNotes = Mettre aussi ses notes à la corbeille
notes-favorite = Ajouter aux favoris
notes-unfavorite = Retirer des favoris
notes-pin = Épingler en haut
notes-unpin = Désépingler
notes-copyLink = Copier le lien
notes-linkCopied = Lien copié : collez-le dans une autre note.
notes-delete = Supprimer
notes-deleted = Note mise à la corbeille
notes-restore = Restaurer
notes-trashHelp = Les notes supprimées restent ici { $days } jours.
notes-trashEmpty = La corbeille est vide
notes-emptyTrash = Vider la corbeille
notes-emptyTrashTitle = Vider la corbeille ?
notes-emptyTrashDescription =
    { $count ->
        [one] La note est supprimée définitivement, avec son historique.
       *[other] Les { $count } notes sont supprimées définitivement, avec leur historique.
    }
notes-title = Titre
notes-text = Texte de la note
notes-textHint = Écrivez en Markdown. [[Titre]] mène à une autre note.
notes-noText = Aucun texte
notes-project = Projet
notes-noProject = Aucun projet
notes-addTag = Ajouter une étiquette
notes-newTag = Nouvelle étiquette…
notes-tagName = Nom de l’étiquette
notes-filterTag = Filtrer par étiquette
notes-anyTag = Toutes les étiquettes
notes-clearFilters = Effacer les filtres
notes-noResult = Aucune note trouvée
notes-noFavorite = Aucune note favorite
notes-empty = Aucune note ici
notes-choose = Aucune note ouverte
notes-chooseDescription = Choisissez-en une dans la liste, ou créez-en une.
notes-mode = Affichage
notes-mode-edit = Édition
notes-mode-split = Côte à côte
notes-mode-preview = Aperçu
notes-saved = Enregistré
notes-saving = Enregistrement…
notes-notSaved = Non enregistré
notes-conflict = Cette note a été modifiée dans une autre fenêtre. Votre texte n’est pas encore enregistré.
notes-takeOther = Prendre l’autre version
notes-keepMine = Garder la mienne
notes-imageRefused = Les images ne sont pas encore gardées dans les notes. Collez plutôt un lien.
notes-backlinks = Citée dans
notes-missingLinks = Notes à créer
notes-linksToOldTitle =
    { $count ->
        [one] Une note mène encore à l’ancien titre.
       *[other] { $count } notes mènent encore à l’ancien titre.
    }
notes-updateLinks = Mettre à jour les liens
notes-history = Historique
notes-historySince = Ce qui a changé depuis cette version
notes-historyRestore = Restaurer cette version
notes-historyClose = Fermer l’historique
notes-historySame = Même texte que maintenant.
notes-historyMore =
    { $count ->
        [one] Encore une ligne.
       *[other] Encore { $count } lignes.
    }
notes-historyEmpty = Aucune version antérieure
notes-historyEmptyDescription = Une version est gardée au plus toutes les 5 minutes pendant l’écriture.
notes-export = Exporter…
notes-exportAll = Exporter toutes les notes…
notes-exportHere = Exporter ici
notes-exported =
    { $count ->
        [one] Une note exportée
       *[other] { $count } notes exportées
    }
notes-importFiles = Importer des fichiers Markdown…
notes-importFolder = Importer un dossier de fichiers…
notes-importChoose = Importer
notes-imported =
    { $count ->
        [one] Une note importée
       *[other] { $count } notes importées
    }
notes-importEmpty = Aucun fichier Markdown à importer
notes-importSkipped =
    { $count ->
        [one] Un fichier n’est pas du texte ou est trop volumineux.
       *[other] { $count } fichiers ne sont pas du texte ou sont trop volumineux.
    }
notes-linkedTasks = Tâches liées
notes-linkNotFound = La cible de ce lien est introuvable
