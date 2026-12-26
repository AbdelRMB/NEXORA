files-label = Fichiers
files-content = Contenu du fichier
files-search = Chercher un fichier
files-options = Affichage
files-actions = Actions
files-width = Largeur de l'arbre
files-favorites = Favoris
files-favorite = Ajouter aux favoris
files-unfavorite = Retirer des favoris
files-onlyChanged = Fichiers modifiés seulement
files-showHidden = Fichiers cachés
files-showIgnored = Fichiers ignorés par Git
files-collapse = Fermer tous les dossiers
files-reload = Actualiser
files-truncated = Ce dossier a trop de fichiers : la suite n'est pas affichée
files-noResult = Aucun fichier trouvé
files-noChange = Aucun fichier modifié
files-emptyFolder = Ce dossier est vide
files-choose = Choisissez un fichier
files-chooseDescription = Son contenu s'affiche ici.
files-back = Revenir aux fichiers
files-find = Chercher dans le fichier
files-findClose = Fermer la recherche
files-previous = Résultat précédent
files-next = Résultat suivant
files-copy = Copier le contenu
files-copied = Contenu copié
files-display = Affichage
files-rendered = Aperçu
files-source = Source
files-openSystem = Ouvrir avec l'application par défaut
files-reveal = Afficher dans l'Explorateur
files-copyPath = Copier le chemin
files-copyRelative = Copier le chemin relatif
files-pathCopied = Chemin copié
files-showChanges = Voir les modifications
files-showHistory = Voir l'historique
files-lines =
    { $count ->
        [one] { $count } ligne
       *[other] { $count } lignes
    }
files-partial = Ce fichier est long : seuls ses 2 premiers Mo sont affichés.
files-empty = Ce fichier est vide
files-binary = Ce fichier n'a pas d'aperçu
files-imageTooLarge = Cette image est trop grande pour être affichée
files-gone = Ce fichier n'existe plus
files-outside = Ce lien mène hors du projet
files-outsideDescription = NEXORA ne lit que les fichiers du projet.
files-runTitle = Exécuter « { $name } » ?
files-run = Exécuter
files-runDescription = Ce fichier est un programme ou un script : l'ouvrir l'exécute sur votre ordinateur. Continuez seulement si vous lui faites confiance.
files-noProject = Ouvrez un projet pour chercher dans ses fichiers.
files-unsaved = Modifications non enregistrées
files-save = Enregistrer
files-indentTabs = Tabulations : { $size }
files-indentSpaces = Espaces : { $size }
files-position = Ln { $line }, col { $column }
files-cursors = { $count } curseurs
files-readOnly = Lecture seule
files-changedOnDisk = Ce fichier a changé sur le disque pendant que vous le modifiiez.
files-takeDisk = Prendre la version du disque
files-keepMine = Garder mes modifications
files-discardTitle = Abandonner les modifications de { $name } ?
files-discard = Abandonner
files-discardDescription = Elles ne sont pas enregistrées. Annulez, puis appuyez sur Ctrl+S pour les garder.
files-quitUnsaved = { $count ->
    [one] 1 fichier a des modifications non enregistrées
   *[other] { $count } fichiers ont des modifications non enregistrées
}
files-newFile = Nouveau fichier
files-newFolder = Nouveau dossier
files-inProject = À la racine du projet.
files-inFolder = Dans { $folder }.
files-newInProject = À la racine du projet. Écrivez le nom avec son extension, par exemple index.html ; src/app.js crée aussi le dossier.
files-newInFolder = Dans { $folder }. Écrivez le nom avec son extension, par exemple index.html ; ui/app.js crée aussi le dossier.
files-pathInvalid = Windows n'accepte pas ce nom : pas de : * ? " < > |, pas de point final, pas de nom réservé comme CON ou NUL. Un / sépare un dossier.
files-cut = Couper
files-copyItem = Copier
files-paste = Coller
files-move = Déplacer
files-moveTitle = Déplacer « { $name } » ?
files-openTerminal = Ouvrir dans un terminal
files-searchIn = Rechercher dans ce dossier
files-name = Nom
files-nameInvalid = Windows n'accepte pas ce nom : pas de / \ : * ? " < > |, pas de point final, pas de nom réservé comme CON ou NUL.
files-create = Créer
files-rename = Renommer
files-renameTitle = Renommer « { $name } »
files-renameConfirm = Renommer
files-duplicate = Dupliquer
files-trash = Mettre à la corbeille
files-trashFileTitle = Mettre « { $name } » à la corbeille ?
files-trashFolderTitle = Mettre le dossier « { $name } » et son contenu à la corbeille ?
files-trashDescription = Vous pourrez le restaurer depuis la Corbeille de Windows.
files-tabs = Fichiers ouverts
files-saveAll = Tout enregistrer (Ctrl+Maj+S)
files-compare = Comparer
files-diskVersion = Sur le disque
files-myVersion = Mes modifications
files-blockChanged = Lignes { $from } à { $to } modifiées depuis le dernier commit ; avant :
files-blockAdded = Lignes { $from } à { $to } ajoutées depuis le dernier commit
files-blockRemoved = { $count ->
    [one] Une ligne supprimée ici depuis le dernier commit :
   *[other] { $count } lignes supprimées ici depuis le dernier commit :
}
files-blockMore = … et { $count } de plus
files-blockRevert = Annuler le bloc
files-blockStage = Indexer le bloc
files-blockSaveFirst = Enregistrez pour indexer
files-blockClose = Fermer
files-blockStaged = Bloc indexé
files-runMenu = Lancer
files-runFile = Exécuter { $name }
files-runSaved = Commandes enregistrées
files-runFound = Trouvées dans le projet
files-runNothing = Rien à lancer dans ce projet
files-content-toggle = Rechercher dans le contenu (Ctrl+Maj+F)
files-content-include = Fichiers à inclure (*.rs, src/**)
files-content-exclude = Fichiers à exclure
files-content-case = Respecter la casse
files-content-word = Mot entier
files-content-regex = Expression régulière
files-content-searching = Recherche…
files-content-found = { $hits ->
    [one] Une ligne
   *[other] { $hits } lignes
} dans { $files ->
    [one] un fichier
   *[other] { $files } fichiers
}
files-content-truncated = Plus de { $hits } lignes : seules les premières sont montrées
files-content-wrong = Recherche impossible
files-content-empty = Rechercher dans les fichiers
files-content-emptyDescription = Tapez un texte : les fichiers ignorés par Git, binaires ou trop gros sont laissés de côté.
files-content-replace = Remplacer (Ctrl+Maj+H)
files-content-with = Remplacer par
files-content-replaceAll = Tout remplacer
files-content-replaceTitle = Remplacer dans { $files ->
    [one] un fichier
   *[other] { $files } fichiers
} ?
files-content-replaceConfirm = Remplacer
files-content-replaceDescription = Les { $lines } lignes montrées sont modifiées et les fichiers écrits tout de suite. Ctrl+Z ne les rend pas : Git garde la version précédente.
files-content-replaceUnsaved = { $count ->
    [one] Un fichier ouvert avec des modifications non enregistrées est laissé de côté.
   *[other] { $count } fichiers ouverts avec des modifications non enregistrées sont laissés de côté.
} Les autres sont écrits tout de suite.
files-content-replaceMore = … et { $count } autres
files-content-replaced = { $count ->
    [one] Un remplacement
   *[other] { $count } remplacements
} dans { $files ->
    [one] un fichier
   *[other] { $files } fichiers
}
files-content-replaceFailed = { $count ->
    [one] Un fichier n'a pas pu être écrit : { $path }
   *[other] { $count } fichiers n'ont pas pu être écrits, dont { $path }
}
files-clash-count = { $count ->
    [one] Un conflit de fusion dans ce fichier
   *[other] { $count } conflits de fusion dans ce fichier
}
files-clash-ours = Garder la mienne
files-clash-theirs = Garder la leur
files-clash-both = Garder les deux
files-clash-next = Conflit suivant
files-clash-none = Plus aucun conflit dans ce fichier.
files-clash-saveFirst = Enregistrez pour marquer résolu
files-clash-markResolved = Marquer comme résolu
files-clash-resolved = Conflit résolu : le fichier est indexé
files-workflow-count =
    { $count ->
        [one] { $count } erreur
       *[other] { $count } erreurs
    }
files-workflow-at = Ligne { $line } : { $what }
files-workflow-next = Montrer
files-workflow-tab = l’indentation contient une tabulation, YAML n’accepte que des espaces
files-workflow-noTrigger = rien ne lance le workflow : « on » est absent ou vide
files-workflow-unknownEvent = GitHub n’a pas d’événement « { $name } »
files-workflow-noJobs = le workflow n’a aucun job
files-workflow-noRunner = le job « { $name } » ne dit pas où il s’exécute (runs-on)
files-workflow-noSteps = le job « { $name } » n’a aucune étape
files-workflow-unknownNeed = « { $name } », attendu par ce job, n’existe pas
files-workflow-emptyStep = cette étape n’a ni « run » ni « uses »
files-workflow-doubleStep = cette étape a à la fois « run » et « uses »
files-workflow-duplicate = « { $name } » est écrit deux fois
files-workflow-openExpression = une expression n’est pas refermée
files-blame-title = Qui a modifié chaque ligne (blame)
files-blame-uncommitted = Pas encore commité
files-showBlame = Voir qui a modifié chaque ligne
files-outline-title = Plan
files-outline-toggle = Plan du fichier
files-outline-empty = Aucun symbole dans ce fichier.
files-outline-noFile = Ouvrez un fichier d’un projet pour lister ses symboles.
files-split-right = Diviser : ce fichier à droite (Ctrl+\)
files-split-down = Diviser : ce fichier en dessous
files-split-beside = Volets côte à côte
files-split-below = Volets l’un au-dessus de l’autre
files-split-move = Déplacer ce fichier dans l’autre volet (Ctrl+\)
files-split-size = Taille du premier volet
files-blame-inline = { $author }, { $when } · { $title }
files-help-ask = { $server } peut vérifier ce code pendant la frappe. Il peut lancer des programmes du projet, comme ses scripts de compilation : autorisez-le seulement pour un projet de confiance.
files-help-yes = Autoriser pour ce projet
files-help-no = Non
files-help-starting = { $server } : démarrage
files-help-missing = { $server } : non installé
files-help-failed = { $server } : arrêté
files-help-busy = { $server } : { $work }
files-help-off = { $server } : désactivé
files-help-menu = Serveur de langage
files-help-install = Copier la commande qui l’installe
files-help-copied = Copié : { $command }
files-help-restart = Redémarrer
files-help-log = Messages du serveur
files-help-noLog = Il n’a rien dit.
files-help-closeLog = Fermer les messages
files-help-stop = Désactiver pour ce projet
files-help-start = Autoriser pour ce projet
files-problems-title = Problèmes du projet
files-problems-none = Aucun problème trouvé
files-places-close = Fermer le panneau
files-problems-count =
    { $errors ->
        [one] { $errors } erreur
       *[other] { $errors } erreurs
    }, { $warnings ->
        [one] { $warnings } avertissement
       *[other] { $warnings } avertissements
    }
files-problems-error = Erreur : { $text }
files-problems-warning = Avertissement : { $text }
files-code-noAnswer = Le serveur de langage n’a pas répondu.
files-code-refused = Le serveur de langage a refusé : { $reason }
files-code-nothing = Rien trouvé pour « { $name } ».
files-code-noFix = Aucune correction à proposer ici.
files-code-outside = « { $name } » est défini hors du projet : { $place }
files-code-definition = Aller à la définition
files-code-uses = Trouver les références
files-code-about = Afficher ce que c’est
files-code-rename = Renommer…
files-code-fixes = Corrections et changements…
files-code-layout = Mettre le fichier en forme
files-code-cut = Couper
files-code-copy = Copier
files-code-paste = Coller
files-code-usesOf = Références de « { $name } » ({ $count })
files-code-definitionsOf = Définitions de « { $name } » ({ $count })
files-code-renameTitle = Renommer « { $name } »
files-code-renamePreview = Voir les changements
files-code-nameInvalid = Un nom sans espace.
files-code-renameAsk = Renommer « { $old } » en « { $name } » ?
files-code-renameWhat =
    { $places ->
        [one] { $places } changement
       *[other] { $places } changements
    } dans { $files ->
        [one] { $files } fichier
       *[other] { $files } fichiers
    }. Les fichiers ouverts dans un onglet ne sont pas enregistrés.
files-code-renameFile = { $path } ({ $count })
files-code-renameMore =
    { $count ->
        [one] et { $count } autre fichier
       *[other] et { $count } autres fichiers
    }
files-code-incomplete = Ce changement déplace aussi des fichiers : NEXORA ne le fait pas.
files-code-noChange = Rien à changer.
files-code-elsewhere = Ce changement touche des fichiers hors du projet : rien n’a été fait.
files-code-written =
    { $count ->
        [one] { $count } fichier modifié
       *[other] { $count } fichiers modifiés
    }
files-page-openFile = Ouvrir un fichier
files-page-openFolder = Ouvrir un dossier
files-page-folders = Dossiers ouverts
files-page-close = Fermer ce dossier
files-page-unsaved = Enregistrez vos modifications avant de fermer ce dossier.
files-page-noGit = Ce dossier n’est pas un projet : ajoutez-le à vos projets pour voir ses commits.
files-page-empty = Aucun fichier ouvert
files-page-emptyHint = Ouvrez un fichier ou un dossier de votre ordinateur. Il n’a pas besoin d’être un projet.
