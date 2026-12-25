snippets-label = Snippets
snippets-count =
    { $count ->
        [one] { $count } snippet
       *[other] { $count } snippets
    }
snippets-search = Rechercher
snippets-new = Nouveau snippet
snippets-edit = Modifier
snippets-save = Enregistrer
snippets-saved = Snippet enregistré
snippets-create = Créer
snippets-add = Ajouter
snippets-back = Revenir à la liste
snippets-actions = Actions
snippets-copy = Copier
snippets-copied = « { $title } » copié
snippets-copyTitle = { $title } (copie)
snippets-duplicate = Dupliquer
snippets-favorite = Ajouter aux favoris
snippets-unfavorite = Retirer des favoris
snippets-file = Classer dans…
snippets-uses =
    { $count ->
        [one] Copié une fois
       *[other] Copié { $count } fois
    }
snippets-moreLines =
    { $count ->
        [one] Une ligne de plus, copiée avec le reste.
       *[other] { $count } lignes de plus, copiées avec le reste.
    }
snippets-all = Tous les snippets
snippets-favorites = Favoris
snippets-categories = Catégories
snippets-category = Catégorie
snippets-noCategory = Sans catégorie
snippets-categoryActions = Actions de la catégorie
snippets-newCategory = Nouvelle catégorie
snippets-categoryName = Nom de la catégorie
snippets-categoryTaken = Une catégorie porte déjà ce nom.
snippets-rename = Renommer…
snippets-renameCategory = Renommer la catégorie
snippets-renameConfirm = Renommer
snippets-moveUp = Monter
snippets-moveDown = Descendre
snippets-deleteCategory = Supprimer la catégorie
snippets-deleteCategoryTitle = Supprimer la catégorie « { $name } » ?
snippets-deleteCategoryDescription =
    { $count ->
        [one] Son snippet est gardé, sans catégorie.
       *[other] Ses { $count } snippets sont gardés, sans catégorie.
    }
snippets-title = Titre
snippets-titlePlaceholder = Annuler le dernier commit
snippets-titleNeeded = Donnez-lui un titre.
snippets-titleLong = Le titre est trop long.
snippets-description = Description
snippets-descriptionPlaceholder = À quoi il sert
snippets-descriptionLong = La description est trop longue.
snippets-code = Code
snippets-codePlaceholder = Écrivez ou collez le code
snippets-codeNeeded = Il n’y a aucun code à enregistrer.
snippets-codeLong = Le code est trop long.
snippets-language = Langage
snippets-automatic = Automatique
snippets-automaticFound = Automatique ({ $language })
snippets-plainText = Texte brut
snippets-project = Projet
snippets-noProject = Aucun projet
snippets-addTag = Étiquette
snippets-newTag = Nouvelle étiquette
snippets-tagName = Nom de l’étiquette
snippets-filterLanguage = Filtrer par langage
snippets-filterTag = Filtrer par étiquette
snippets-filterProject = Filtrer par projet
snippets-anyLanguage = Tous les langages
snippets-anyTag = Toutes les étiquettes
snippets-anyProject = Tous les projets
snippets-clearFilters = Effacer les filtres
snippets-noResult = Aucun snippet trouvé
snippets-noFavorite = Aucun snippet favori
snippets-empty = Aucun snippet pour l’instant
snippets-choose = Choisissez un snippet
snippets-chooseDescription = Son code s’affiche ici, prêt à être copié.
snippets-sort-recent = Les plus récents d’abord
snippets-sort-used = Les plus copiés d’abord
snippets-sort-name = Par nom
snippets-delete = Supprimer
snippets-deleteTitle = Supprimer « { $title } » ?
snippets-deleteDescription = Cette action est définitive.
snippets-giveUpTitle = Abandonner vos modifications ?
snippets-giveUp = Abandonner
snippets-giveUpDescription = Ce que vous avez écrit dans ce snippet n’est pas enregistré.
snippets-import = Importer…
snippets-importChoose = Choisir
snippets-importTitle = Importer des snippets
snippets-importRun = Importer
snippets-importNew =
    { $count ->
        [0] Aucun nouveau snippet.
        [one] Un nouveau snippet.
       *[other] { $count } nouveaux snippets.
    }
snippets-importThere =
    { $count ->
        [one] Un snippet existe déjà, avec le même titre et le même langage :
       *[other] { $count } snippets existent déjà, avec le même titre et le même langage :
    }
snippets-duplicates-skip = Garder les miens
snippets-duplicates-replace = Remplacer les miens par ceux du fichier
snippets-duplicates-both = Garder les deux
snippets-imported =
    { $count ->
        [0] Rien à importer
        [one] Un snippet importé
       *[other] { $count } snippets importés
    }
snippets-importEmpty = Ce fichier ne contient aucun snippet.
snippets-importFormat = Ce fichier n’est pas un export de snippets.
snippets-importVersion = Ce fichier vient d’une version plus récente de NEXORA.
snippets-importSize = Ce fichier est trop gros.
snippets-importEntry = Le snippet { $index } du fichier n’est pas valable. Rien n’a été importé.
snippets-export = Exporter…
snippets-exported = Snippets exportés
snippets-fillTitle = Compléter « { $title } »
snippets-fillDescription = Un champ laissé vide garde son nom dans le code.
snippets-fillPreview = Ce qui sera copié
snippets-noSelection = Sélectionnez d’abord du texte dans un fichier ou un terminal.
snippets-importGists = Importer depuis GitHub Gists…
snippets-gistsReading = Lecture de vos gists…
snippets-gistsFrom = Vos GitHub Gists
snippets-gistsEmpty = Vos gists ne contiennent aucun fichier à importer.
snippets-gistsLeftOut =
    { $count ->
        [one] Un fichier ne peut pas être importé : il est vide ou trop gros.
       *[other] { $count } fichiers ne peuvent pas être importés : ils sont vides ou trop gros.
    }
