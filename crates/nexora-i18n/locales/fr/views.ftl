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
views-dashboard-empty-shortcutsHint = Ajoutez un projet, une commande, une note, une vue ou une adresse web avec le bouton +.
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
views-dashboard-reset = Disposition par défaut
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
views-project-openOnGitHub = Ouvrir sur GitHub
views-project-overview = Vue d'ensemble
views-project-pathCopied = Chemin copié
views-project-sections = Sections du projet
views-project-settings-addTag = Ajouter un tag
views-project-settings-color = Couleur
views-project-settings-description = Description
views-project-settings-editor = Éditeur
views-project-settings-editorDefault = Éditeur par défaut
views-project-settings-name = Nom affiché
views-project-settings-nameDescription = Le dossier reste { $folder }. Laissez vide pour afficher le nom du dossier.
views-project-settings-removeTag = Retirer le tag { $tag }
views-project-settings-removeTitle = Retirer de NEXORA
views-project-settings-reset = Annuler les modifications
views-project-settings-save = Enregistrer
views-project-settings-saved = Projet enregistré
views-project-settings-status = Statut
views-project-settings-statusDescription = Les projets archivés quittent la liste par défaut mais restent trouvables ; les projets masqués n'apparaissent que dans la vue Masqués.
views-project-settings-tags = Tags
views-project-soon-git = Modifications, commits, branches et historique du dépôt, sans quitter NEXORA.
views-project-soonTitle = { $module } : bientôt disponible
views-project-tabs-files = Fichiers
views-project-tabs-git = Git
views-project-tabs-notes = Notes
views-project-tabs-overview = Vue d'ensemble
views-project-tabs-settings = Paramètres
views-project-tabs-tasks = Tâches
views-project-tabs-terminals = Terminaux
views-project-technologies = Technologies
views-project-terminals = Terminaux

views-environments-description = Les outils de développement trouvés sur cet ordinateur. NEXORA n'installe rien.
views-environments-refresh = Relire les outils
views-environments-reading = Lecture des outils…
views-environments-none = Aucun outil connu
views-environments-tools = Outils
views-environments-summary = { $found } outils trouvés sur { $total }
views-environments-installed = Version { $version }
views-environments-missing = Non installé
views-environments-storeAlias = Alias du Microsoft Store
views-environments-failed = Version illisible
views-environments-installs = { $count } installations
views-environments-install = Installer
views-environments-active = Active
views-environments-aliasNote = Alias du Store, pas une installation
views-environments-showPath = Afficher les dossiers du PATH
views-environments-hidePath = Masquer les dossiers du PATH
views-environments-duplicate = Doublon
views-environments-notFound = Introuvable
views-environments-expected = Environnement
views-environments-noExpected = Ce projet n'indique aucune version d'outil.
views-environments-sources = Lu dans .nvmrc, package.json, go.mod, rust-toolchain, pyproject.toml, .tool-versions, global.json…
views-environments-mismatch = Ce projet attend { $tool } { $expected }, { $installed } est installé.
views-environments-fit-compatible = Compatible
views-environments-fit-incompatible = Incompatible
views-environments-fit-missing = Absent
views-environments-fit-unknown = Inconnu
views-environments-variables = Variables d'environnement
views-environments-variablesHint = Elles sont données aux terminaux et aux commandes du projet (profil par défaut). Les valeurs secrètes restent dans le coffre de Windows.
views-environments-noVars = Aucune variable dans ce profil.
views-environments-key = Nom
views-environments-keyHint = NOM_DE_VARIABLE
views-environments-value = Valeur
views-environments-secret = Secrète
views-environments-add = Ajouter
views-environments-reveal = Afficher ou masquer la valeur
views-environments-copy = Copier la valeur
views-environments-copied = Valeur copiée
views-environments-deleteVar = Supprimer la variable
views-environments-profileDefault = { $name } (par défaut)
views-environments-makeDefault = Définir par défaut
views-environments-deleteProfile = Supprimer le profil
views-environments-newProfile = Nouveau profil
views-environments-profileHint = test
views-environments-addProfile = Ajouter le profil
views-environments-import = Importer { $file }
views-environments-imported = { $count } variables importées
views-dashboard-empty-pinnedNotes = Aucune note épinglée
views-dashboard-empty-pinnedNotesHint = Épinglez une note depuis son menu pour la garder ici.
views-dashboard-empty-tasks = Rien à faire pour le moment
views-dashboard-empty-tasksHint = Les tâches en retard, à finir aujourd’hui et en cours s’affichent ici.
views-dashboard-widgets-notifications = Notifications
views-dashboard-widgets-pinnedNotes = Notes épinglées
views-dashboard-widgets-tasks = Tâches à faire
views-dashboard-widgets-gitHub = Activité GitHub
views-dashboard-presets = Dispositions
views-dashboard-preset-code = Focus code
views-dashboard-preset-review = Revue GitHub
views-dashboard-preset-planning = Gestion de projet
views-dashboard-undo = Annuler
views-dashboard-replaced = Disposition remplacée
views-dashboard-gallery = Widgets
views-dashboard-galleryClose = Fermer la galerie
views-dashboard-galleryHint = Cliquez sur un widget pour l’ajouter à la fin, ou faites-le glisser à sa place.
views-dashboard-galleryEmpty = Tous les widgets sont sur le tableau de bord.
views-dashboard-github-failed = Le dernier workflow a échoué
views-dashboard-empty-gitHub = Rien ne vous attend sur GitHub
views-dashboard-empty-gitHubHint = Les workflows en échec, les revues demandées et vos pull requests ouvertes s’affichent ici.
views-dashboard-about-recentProjects = Les derniers projets ouverts, avec leur éditeur et leur terminal.
views-dashboard-about-favorites = Vos projets épinglés, avec leur branche et leur état Git.
views-dashboard-about-recentlyModified = Les projets dont les fichiers ont changé en dernier.
views-dashboard-about-gitAttention = Les dépôts avec des conflits, des modifications ou des commits en attente.
views-dashboard-about-terminals = Les terminaux ouverts et ce qui y tourne.
views-dashboard-about-gitActivity = Le dernier commit de chaque dépôt, ou seulement les vôtres.
views-dashboard-about-gitHub = Les workflows en échec, les pull requests à relire et les vôtres.
views-dashboard-about-tasks = Les tâches en retard, du jour ou en cours.
views-dashboard-about-notifications = Les dernières notifications.
views-dashboard-about-pinnedNotes = Les notes que vous avez épinglées.
views-dashboard-about-shortcuts = Des boutons pour un projet, une commande enregistrée ou une vue.
views-dashboard-about-discovery = La dernière recherche de projets et ses résultats.
views-dashboard-about-gettingStarted = Les premiers pas dans NEXORA.
views-dashboard-about-build = Version, commit et plateforme.
views-environments-managers = Gestionnaires de versions
views-environments-noVersions = Aucune version installée avec lui
views-environments-showVars = Afficher les variables système
views-environments-hideVars = Masquer les variables système
views-environments-varsHint = Lecture seule. Les valeurs qui ressemblent à des secrets restent masquées.
views-environments-hidden = Valeur masquée
views-project-tabs-dependencies = Dépendances
views-dependencies-search = Rechercher une dépendance
views-dependencies-count =
    { $count ->
        [one] { $count } dépendance
       *[other] { $count } dépendances
    }
views-dependencies-refresh = Relire les manifestes
views-dependencies-none = Aucune dépendance déclarée
views-dependencies-noneHint = NEXORA lit package.json, Cargo.toml, go.mod, pyproject.toml, requirements.txt, pom.xml et composer.json.
views-dependencies-noMatch = Aucune dépendance ne correspond
views-dependencies-invalid = Non valide
views-dependencies-anyVersion = Toute version
views-dependencies-scope-runtime = Exécution
views-dependencies-scope-dev = Développement
views-dependencies-scope-build = Compilation
views-dependencies-scope-peer = Paire
views-dependencies-scope-optional = Facultative
views-search-field = Tout rechercher
views-search-placeholder = Rechercher des projets, tâches, notes, fichiers, commits…
views-search-kind = Type
views-search-kind-any = Tous les types
views-search-project = Projet
views-search-project-any = Tous les projets
views-search-period = Période
views-search-period-any = N'importe quand
views-search-period-day = Dernières 24 heures
views-search-period-week = 7 derniers jours
views-search-period-month = 30 derniers jours
views-search-period-year = Dernière année
views-search-more = Afficher plus
views-search-all = Tout afficher
views-search-start = Rechercher dans NEXORA
views-search-startHint = Projets, tâches, notes, snippets, fichiers, commits, branches, outils, ainsi que les pull requests et issues déjà lues.
views-search-none = Aucun résultat
views-search-noneHint = Modifiez les mots ou les filtres.
views-search-places = Les fichiers, commits et branches viennent de vos projets favoris et récents. Choisissez un projet pour chercher dans un autre.
views-dashboard-shortcuts-url = Adresse web…
views-dashboard-shortcuts-urlTitle = Ajouter une adresse web
views-dashboard-shortcuts-urlLabel = Adresse
views-dashboard-shortcuts-urlAdd = Ajouter
views-dashboard-shortcuts-urlInvalid = Ce n’est pas une adresse web (https://…).
views-stats-description = Calculées sur cet ordinateur. Rien n’est envoyé.
views-stats-period = Période
views-stats-week = 7 jours
views-stats-month = 30 jours
views-stats-year = 1 an
views-stats-refresh = Recompter
views-stats-export = Exporter en CSV
views-stats-exported = Statistiques exportées
views-stats-projects = Projets
views-stats-active =
    { $count ->
        [one] { $count } actif ce mois-ci
       *[other] { $count } actifs ce mois-ci
    }
views-stats-repositories = Dépôts Git
views-stats-onGitHub = { $count } sur GitHub
views-stats-commits = Vos commits
views-stats-inProjects =
    { $count ->
        [one] dans { $count } projet
       *[other] dans { $count } projets
    }
views-stats-commitCount =
    { $count ->
        [one] { $count } commit
       *[other] { $count } commits
    }
views-stats-counting = Comptage des commits…
views-stats-noCommit = Aucun commit de vous sur cette période.
views-stats-calendar = Chaque jour de l’année
views-stats-less = Moins
views-stats-more = Plus
views-stats-dayValue = { $day } : { $value }
views-stats-weekValue = { $first } – { $last } : { $value }
views-stats-byProject = Commits par projet
views-stats-time = Temps passé
views-stats-timeByProject = Temps par projet
views-stats-timeOff = Désactivé. NEXORA peut mesurer le temps passé sur chaque projet pendant que vous l’utilisez, et rien d’autre sur l’ordinateur.
views-stats-noTime = Aucun temps mesuré sur cette période pour l’instant.
views-stats-openPrivacy = Paramètres de confidentialité
views-stats-minutes = { $minutes } min
views-stats-hours = { $hours } h { $minutes }
views-stats-languages = Langages
views-stats-technologies = Technologies
views-stats-disks = Disques
views-stats-unknown = Inconnu
views-stats-others =
    { $count ->
        [one] { $count } autre
       *[other] { $count } autres
    }
views-stats-tasksDone = Tâches terminées
views-stats-tasksOpen = { $open } en cours, { $late } en retard
views-stats-taskCount =
    { $count ->
        [one] { $count } tâche
       *[other] { $count } tâches
    }
views-stats-taskAverage = Terminées en moyenne { $time } après leur création.
views-stats-noTask = Aucune tâche terminée sur cette période.
views-stats-terminals = Terminaux ouverts
views-stats-terminalCount =
    { $count ->
        [one] { $count } terminal
       *[other] { $count } terminaux
    }
views-stats-noTerminal = Aucun terminal ouvert sur cette période.
views-stats-commands = Commandes enregistrées lancées
views-stats-resources = Ressources utilisées
views-stats-cpu = Processeur
views-stats-memory = Mémoire
views-stats-total = Total
views-stats-percent = { $value } %
views-stats-ownerApp = NEXORA
views-stats-ownerTerminal = Terminal
views-stats-ownerTools = Git et autres outils
views-stats-health = NEXORA
views-stats-healthScan = Dernière recherche complète
views-stats-healthGit = Dernière lecture des dépôts
views-stats-healthQuota = Requêtes GitHub restantes
views-stats-healthDatabase = Base de données
views-stats-healthCache = Cache GitHub
views-dashboard-widgets-commits = Commits de la semaine
views-dashboard-widgets-languages = Langages
views-dashboard-widgets-activeProjects = Projets actifs
views-dashboard-about-commits = Vos commits des sept derniers jours.
views-dashboard-about-languages = Les principaux langages de vos projets.
views-dashboard-about-activeProjects = Projets modifiés dans les trente derniers jours.
views-dashboard-empty-commits = Aucun commit de vous cette semaine
views-dashboard-empty-commitsOff = Les statistiques de commits sont désactivées
views-dashboard-empty-languages = Aucun langage trouvé pour l’instant
views-dashboard-empty-activeProjects = Aucun projet modifié ce mois-ci
views-extensions-description = Choisissez les parties de NEXORA que vous utilisez, et ajoutez-en d’autres.
views-extensions-pageOff = { $name } : extension non installée
views-extensions-pageOffDescription = Vos données sont toujours là. Installez l’extension pour les retrouver.
views-extensions-turnOn = Activer
views-extensions-about-github = Dépôts, issues, pull requests, Actions et releases.
views-extensions-about-tasks = Tâches de vos projets, avec échéances et rappels.
views-extensions-about-notes = Notes Markdown, globales ou d’un projet.
views-extensions-about-snippets = Extraits de code à garder et à copier.
views-extensions-about-environments = Outils de développement de cet ordinateur, versions et variables des projets.
views-extensions-about-statistics = Commits, tâches, terminaux et temps, comptés sur cet ordinateur.
views-extensions-about-docker = Conteneurs, images et journaux du moteur Docker de cet ordinateur. Les démarre, les arrête et les supprime à votre demande.
views-extensions-about-kubernetes = Pods et journaux des clusters que votre kubectl connaît. Lecture seule.
views-extensions-about-forges = Merge requests, issues et pipelines des projets sur GitLab et Bitbucket. Lecture seule.
views-extensions-about-databases = Bases SQLite, PostgreSQL et MySQL : tables, requêtes et lignes. Ne fait que les lire, sauf si vous autorisez les changements.
views-extensions-can-projectsRead = Lire la liste des projets
views-extensions-can-gitRead = Lire les dépôts et leur historique
views-extensions-can-gitWrite = Modifier les dépôts (commit, push)
views-extensions-can-githubRead = Lire GitHub avec votre compte
views-extensions-can-githubWrite = Écrire sur GitHub avec votre compte
views-extensions-can-terminalCreate = Ouvrir des terminaux
views-extensions-can-notificationsSend = Envoyer des notifications
views-extensions-can-network = Se connecter à { $domain }
views-extensions-can-storageOwn = Garder ses données sur cet ordinateur
views-extensions-can-filesReadProject = Lire les fichiers des projets
views-extensions-projectTab = onglet { $name } des projets
views-extensions-adds-views = Pages : { $names }
views-extensions-adds-commands = Commandes : { $names }
views-extensions-adds-widgets = Tableau de bord : { $names }
views-extensions-adds-search = Résultats de recherche : { $names }
views-extensions-adds-statusBar = Barre de statut : { $names }
views-extensions-adds-settings = Paramètres : { $names }
views-extensions-addsTitle = Ce qu’elle ajoute
views-extensions-canTitle = Ce qu’elle peut faire
views-extensions-journalTitle = Activité récente
views-extensions-event-enabled = Activée
views-extensions-event-disabled = Désactivée
views-extensions-event-granted = Autorisé : { $permission }
views-extensions-event-revoked = N’est plus autorisé : { $permission }
views-extensions-event-denied = Refusé : { $permission }
views-extensions-event-failed = Arrêtée : { $error }
views-extensions-eventLine = { $event } · { $when }
views-extensions-incompatible = Non compatible
views-extensions-failed = Arrêtée après une erreur
views-extensions-settings = Paramètres
views-extensions-offDescription = Ses pages, commandes, widgets et résultats de recherche disparaissent. Vos données restent sur cet ordinateur.
views-extensions-offConfirm = Désactiver
views-extensions-install = Installer depuis un fichier…
views-extensions-installTitle = Installer { $name } ?
views-extensions-installConfirm = Installer
views-extensions-updateTitle = Mettre à jour { $name } ?
views-extensions-update = Mettre à jour
views-extensions-onTitle = Activer { $name } ?
views-extensions-consent = Version { $version }, par { $author }. NEXORA ne vérifie pas qui est l’auteur : ne continuez que si vous faites confiance à la provenance de ce fichier. Clé de l’auteur : { $key }. Ce qu’elle demande :
views-extensions-asks = { $permission }
views-extensions-asksSensitive = { $permission } (sensible)
views-extensions-asksNothing = Aucune autorisation
views-extensions-installed = Extension installée
views-extensions-added = Ajoutée depuis un fichier
views-extensions-remove = Désinstaller
views-extensions-removeTitle = Désinstaller { $name } ?
views-extensions-removeDescription = L’extension et tout ce qu’elle garde sur cet ordinateur sont supprimés.
views-extensions-back = Retour aux extensions
views-extensions-pageOf = Page de l’extension { $name }
views-extensions-running = L’extension travaille…
views-extensions-done = L’extension n’a rien à montrer.
views-extensions-stopped = Elle a été désactivée. Vous pouvez la réactiver dans la liste.
views-extensions-revoke = Retirer : { $permission }
views-extensions-search = Rechercher une extension
views-extensions-refresh = Actualiser le catalogue
views-extensions-partInstalled = Installées ({ $count })
views-extensions-partAvailable = Disponibles ({ $count })
views-extensions-nothing = Aucune extension ne correspond.
views-extensions-loading = Lecture du catalogue…
views-extensions-offline = Les autres extensions ne peuvent pas être affichées.
views-extensions-choose = Choisissez une extension
views-extensions-chooseHint = Ce qu’elle fait et ce qu’elle peut lire s’affiche ici.
views-extensions-off = Désactivée
views-extensions-included = Fournie avec NEXORA
views-extensions-fromCatalogue = Catalogue NEXORA
views-extensions-by = { $author } · version { $version }
views-extensions-installName = Installer { $name }
views-extensions-updateName = Mettre à jour { $name }
views-extensions-open = Ouvrir
views-extensions-consentListed = Version { $version }, par { $author }, depuis le catalogue NEXORA. Ce qu’elle demande :
views-project-copyLink = Copier le lien NEXORA
views-project-linkCopied = Lien copié
views-dependencies-check = Vérifier les versions
views-dependencies-consentTitle = Chercher les nouvelles versions et les failles ?
views-dependencies-consentConfirm = Vérifier
views-dependencies-consentSent = Les noms et les versions des dépendances sont envoyés à deps.dev, un service public de Google. Ni compte, ni code, ni nom de projet.
views-dependencies-consentKept = Les paquets locaux, ceux du projet et ceux d’un registre privé qu’il nomme sont laissés de côté.
views-dependencies-consentBack = Cela n’arrive que si vous le demandez. Paramètres › Confidentialité retire cet accord.
views-dependencies-notChecked = non vérifiée
views-dependencies-unknown = non publiée
views-dependencies-upToDate = à jour
views-dependencies-latest = dernière : { $version }
views-dependencies-newer = { $version } disponible
views-dependencies-vulnerable = { $count ->
        [one] { $count } faille dans { $version }
       *[other] { $count } failles dans { $version }
    }
views-dependencies-score = gravité { $score }
views-dependencies-summary = { $outdated ->
        [0] Aucune nouvelle version
        [one] { $outdated } nouvelle version
       *[other] { $outdated } nouvelles versions
    }, { $vulnerable ->
        [0] aucune faille connue
        [one] { $vulnerable } dépendance avec une faille
       *[other] { $vulnerable } dépendances avec une faille
    }
views-dependencies-allGood = Tout ce qui a été vérifié est à jour, sans faille connue.
views-dependencies-onlyLate = Seulement celles-ci
views-servers-title = Serveurs locaux
views-servers-none = Aucun serveur de développement en cours.
views-servers-every = Montrer tous les programmes qui écoutent un port
views-servers-network = écoute sur le réseau
views-servers-open = Ouvrir dans le navigateur
views-servers-copy = Copier l’adresse
views-servers-copied = Adresse copiée
views-servers-stop = Arrêter le programme
views-servers-stopTitle = Arrêter { $program } ?
views-servers-stopPort = Il s’arrête aussitôt, et le port { $port } est de nouveau libre.
views-servers-stopLost = Ce qu’il n’a pas enregistré est perdu.
views-servers-stopped = Le programme a été arrêté
views-explain-diff = Résumer ce commit
views-explain-output = Expliquer cette sortie
views-explain-consent = Ce texte sera envoyé à Gemini (Google) avec votre clé. Rien ne part avant l’appui sur Envoyer. Les fichiers qui peuvent contenir des identifiants sont écartés et les secrets connus masqués ; relisez-le quand même.
views-explain-sent = Ce qui sera envoyé
views-explain-send = Envoyer
views-explain-waiting = Gemini lit…
views-explain-copy = Copier la réponse
views-explain-copied = Réponse copiée
views-explain-close = Fermer
views-explain-nothing = Il n’y a rien à envoyer : aucun texte, ou seulement des fichiers qui peuvent contenir des identifiants.
views-project-tabs-requests = Requêtes
