common-errors-CANCELLED = L'opération a été annulée.
common-errors-CONFLICT = L'opération entre en conflit avec l'état actuel. Actualisez et réessayez.
common-errors-DB_BACKUP_FAILED = La sauvegarde de la base de données a échoué.
common-errors-DB_BUSY = La base de données est occupée. Réessayez dans un instant.
common-errors-DB_CORRUPTED = La base de données est endommagée. Restaurez une sauvegarde dans Paramètres › Stockage.
common-errors-DB_MIGRATION_FAILED = La base de données n'a pas pu être mise à jour. Une sauvegarde a été conservée dans le dossier des sauvegardes.
common-errors-DB_NEWER_THAN_APP = La base de données a été créée par une version plus récente de NEXORA (schéma { $version }, cette version prend en charge { $supported }). Installez la dernière version. Vos données n'ont pas été modifiées.
common-errors-DB_UNAVAILABLE = La base de données ne peut pas être ouverte. Vérifiez que le disque est disponible et qu'il n'est pas plein.
common-errors-DISCOVERY_ALREADY_RUNNING = Une analyse est déjà en cours.
common-errors-DISCOVERY_NO_ROOTS = Rien à analyser : choisissez au moins un disque ou un dossier.
common-errors-DISK_FULL = Le disque est plein : rien n'a été écrit. Libérez de la place, puis réessayez.
common-errors-EDITOR_NOT_FOUND = Aucun éditeur de code n'a été trouvé. Choisissez-en un, ou une ligne de commande personnalisée, dans Paramètres › Général.
common-errors-GITHUB_AUTH_EXPIRED = Votre connexion GitHub a expiré ou a été révoquée. Reconnectez-vous.
common-errors-GITHUB_DEVICE_DENIED = L'autorisation a été refusée sur GitHub.
common-errors-GITHUB_DEVICE_EXPIRED = Le code a expiré avant d'être approuvé. Recommencez.
common-errors-GITHUB_DEVICE_FLOW_UNAVAILABLE = Cette version ne peut pas se connecter par le navigateur : utilisez un jeton personnel.
common-errors-GITHUB_FORBIDDEN = GitHub a refusé : votre connexion ou votre compte n'a pas l'autorisation nécessaire pour cette action.
common-errors-GITHUB_NOT_CONNECTED = Connectez d'abord votre compte GitHub (Paramètres › GitHub).
common-errors-GITHUB_NOT_FOUND = GitHub ne le trouve pas : il a été supprimé, ou il est privé et votre compte n'y a pas accès.
common-errors-GITHUB_OFFLINE = GitHub est injoignable. Les dernières informations connues sont affichées.
common-errors-GITHUB_ORG_RESTRICTED = L'organisation { $org } restreint les applications tierces. Demandez à ses propriétaires d'approuver NEXORA, ou utilisez un jeton personnel.
common-errors-GITHUB_RATE_LIMITED = Le quota de l'API GitHub est épuisé. Réessayez dans quelques minutes.
common-errors-GITHUB_TOKEN_INVALID = GitHub refuse ce jeton. Vérifiez qu'il est complet et non expiré.
common-errors-GITHUB_UNAVAILABLE = GitHub a répondu par une erreur. Réessayez plus tard.
common-errors-GITHUB_VALIDATION = GitHub a refusé la demande : { $message }
common-errors-GIT_AUTH_REQUIRED = Git n'a pas pu s'authentifier auprès du remote. Vérifiez que Git Credential Manager est configuré (HTTPS), que votre clé SSH est chargée dans l'agent SSH et que votre compte a accès à ce dépôt.
common-errors-GIT_BRANCH_EXISTS = Une branche nommée « { $branch } » existe déjà.
common-errors-GIT_BRANCH_NOT_MERGED =
    { $commits ->
         [one] { $commits } commit de { $branch } n'existe nulle part ailleurs.
        *[other] { $commits } commits de { $branch } n'existent nulle part ailleurs.
    }
common-errors-GIT_COMMIT_PUSHED = Ce commit est déjà sur GitHub : l'annuler réécrirait l'historique partagé.
common-errors-GIT_CONFLICT = Le dépôt contient des conflits à résoudre d'abord.
common-errors-GIT_DIRTY = Des modifications locales seraient écrasées. Faites un commit ou mettez-les de côté (stash) d'abord.
common-errors-GIT_DIVERGED = La branche et son upstream ont toutes deux de nouveaux commits : un pull en avance rapide est impossible.
common-errors-GIT_DUBIOUS_OWNERSHIP = Git refuse ce dépôt car le dossier appartient à un autre utilisateur. Ajoutez-le à safe.directory dans votre configuration Git pour lui faire confiance.
common-errors-GIT_FAILED = Git n'a pas pu terminer l'opération.
common-errors-GIT_IDENTITY_MISSING = Git ne sait pas qui vous êtes : indiquez votre nom et votre adresse e-mail.
common-errors-GIT_LOCKED = Une autre application utilise ce dépôt. Réessayez quand elle aura terminé.
common-errors-GIT_NETWORK = Git n'a pas pu joindre le remote. Vérifiez votre connexion.
common-errors-GIT_NON_FAST_FORWARD = Le remote contient des commits que vous n'avez pas en local. Récupérez-les d'abord avec un pull.
common-errors-GIT_NOTHING_TO_COMMIT = Il n'y a rien à committer.
common-errors-GIT_NOT_A_REPO = Ce dossier n'est pas un dépôt Git.
common-errors-GIT_NOT_INSTALLED = Git est introuvable sur cet ordinateur. Installez Git { $minimum } ou plus récent depuis git-scm.com, puis redémarrez NEXORA.
common-errors-GIT_NO_UPSTREAM = Cette branche n'est pas encore publiée : elle n'a pas de branche upstream.
common-errors-GIT_REF_INVALID = « { $ref } » n'est pas un nom de branche ou de référence valide.
common-errors-GIT_UNSAFE_CONFIG = NEXORA ne lit pas ce dépôt : sa configuration Git nomme des programmes d'une façon qui ne peut pas être neutralisée. Regardez son fichier .git/config.
common-errors-GIT_VERSION_UNSUPPORTED = Git { $version } est trop ancien. NEXORA a besoin de Git { $minimum } ou plus récent.
common-errors-INTERNAL = Une erreur inattendue s'est produite. Les détails ont été écrits dans le fichier de log.
common-errors-INVALID_ARGUMENT = La demande contient une valeur non valide.
common-errors-JOB_ALREADY_RUNNING = Cette tâche est déjà en cours.
common-errors-NOT_FOUND = L'élément demandé n'existe plus.
common-errors-PATH_ACCESS_DENIED = L'accès à ce fichier ou à ce dossier a été refusé.
common-errors-PATH_INVALID = Ce chemin n'est pas valide.
common-errors-PATH_NOT_FOUND = Ce fichier ou ce dossier n'existe pas.
common-errors-PATH_OUTSIDE_ROOT = Ce chemin est en dehors du dossier autorisé.
common-errors-PATH_TOO_LONG = Ce chemin est trop long.
common-errors-PATH_EXISTS = Un fichier ou un dossier de ce nom existe déjà ici.
common-errors-PERMISSION_DENIED = Vous n'avez pas l'autorisation de faire cela.
common-errors-PROCESS_FAILED = Le programme { $program } a échoué.
common-errors-PROCESS_NOT_FOUND = Le programme { $program } est introuvable. Vérifiez qu'il est installé et présent dans le PATH.
common-errors-PROCESS_OUTPUT_TOO_LARGE = Le programme { $program } a produit trop de sortie et a été arrêté.
common-errors-PROCESS_TIMEOUT = Le programme { $program } a pris trop de temps et a été arrêté.
common-errors-PROJECT_DELETE_REFUSED =
    Ce dossier ne peut pas être supprimé depuis NEXORA { $reason ->
         [volumeRoot] : c'est un disque entier.
         [protectedFolder] : c'est votre dossier utilisateur ou un dossier de NEXORA.
         [notRepository] : ce n'est pas un dépôt Git.
         [link] : c'est un lien vers un autre dossier.
        *[other] .
    }
common-errors-PROJECT_IN_USE = { $path } est utilisé par un autre programme. Fermez les terminaux, éditeurs et programmes qui l'utilisent, puis réessayez.
common-errors-PROJECT_MOVE_REFUSED =
    Ce dossier ne peut pas être déplacé { $reason ->
         [volumeRoot] : c'est un disque entier.
         [protectedFolder] : c'est votre dossier utilisateur ou un dossier de NEXORA.
         [link] : c'est un lien vers un autre dossier.
         [linked] : c'est un worktree ou un sous-module d'un autre dépôt.
         [targetInside] : il contient le dossier des dépôts.
        *[other] .
    }
common-errors-SECRET_NOT_FOUND = L'identifiant est introuvable. Reconnectez-vous.
common-errors-SECRET_STORE_UNAVAILABLE = Le coffre d'identifiants du système n'est pas disponible. Les secrets ne peuvent pas être enregistrés.
common-errors-SECRET_TOO_LARGE = Cette valeur est trop grande pour le coffre d'identifiants du système.
common-errors-TAG_NAME_TAKEN = Un tag nommé « { $name } » existe déjà. Fusionnez plutôt les deux tags.
common-errors-TERMINAL_CONSENT_REQUIRED = Cette commande ne s'exécute qu'après votre accord.
common-errors-TERMINAL_LIMIT_REACHED = { $limit } terminaux sont déjà ouverts. Fermez-en un pour en ouvrir un autre.
common-errors-UPDATE_UNAVAILABLE = Le serveur de mises à jour est injoignable. Réessayez plus tard.
common-errors-UPDATE_INVALID = La mise à jour n'a pas passé les contrôles de sécurité et n'a pas été installée.
common-errors-UPDATE_INSTALL_FAILED = La mise à jour vers la version { $version } ne s'est pas installée. La version précédente est toujours en place.
common-errors-AI_KEY_INVALID = Google refuse cette clé Gemini. Vérifiez-la dans Paramètres › Git. Une nouvelle clé peut mettre une minute à fonctionner.
common-errors-AI_KEY_MISSING = Ajoutez votre clé Gemini dans Paramètres › Git pour vous en servir.
common-errors-AI_QUOTA = Le quota de votre clé Gemini est épuisé. Réessayez plus tard.
common-errors-AI_UNAVAILABLE = Gemini est injoignable ou n'a pas répondu. Réessayez plus tard.
common-errors-TIMEOUT = L'opération a pris trop de temps et a été arrêtée.
common-errors-TRASH_FAILED = Windows n'a pas pu envoyer le dossier dans la Corbeille. Un fichier est peut-être ouvert dans une autre application.
common-errors-UNKNOWN = Une erreur inattendue s'est produite.
common-errors-UNSUPPORTED_PLATFORM = Cette fonctionnalité n'est pas disponible sur ce système.
common-startup-failed = NEXORA n'a pas pu démarrer
common-errors-PLUGIN_INCOMPATIBLE = Cette extension a été écrite pour une autre version de NEXORA.
common-errors-PLUGIN_PERMISSION_DENIED = Cette extension n’a pas l’autorisation nécessaire ({ $permission }).
common-errors-PLUGIN_FAILED = L’extension s’est arrêtée à cause d’une erreur.
common-errors-PLUGIN_INVALID = Ce fichier n’est pas une extension acceptée par NEXORA.
common-errors-REGISTRY_UNAVAILABLE = deps.dev n’a pas pu être joint. Réessayez plus tard.
common-errors-REQUEST_VARIABLE_MISSING = La variable { $name } n’a pas de valeur dans ce profil.
common-errors-REQUEST_SECRET = Non enregistré : { $header } contient un secret en clair. Mettez-le dans une variable secrète du projet, puis écrivez ici { "{{TOKEN}}" }, avec le nom de la variable.
common-errors-DATABASE_UNAVAILABLE = Cette base est injoignable. Vérifiez son adresse et qu’elle est démarrée.
common-errors-DATABASE_PASSWORD = La base refuse cet utilisateur ou ce mot de passe.
common-errors-DATABASE_READ_ONLY = Cette connexion ne fait que lire. Autorisez les changements dans ses réglages pour exécuter cette requête.
common-errors-DATABASE_REFUSED = La base a répondu : { $message }
common-errors-DOCKER_UNAVAILABLE = Docker ne répond pas. Est-il installé et démarré ?
common-errors-DOCKER_FORBIDDEN = Docker refuse l’accès à ce compte Windows.
common-errors-DOCKER_REFUSED = Docker a refusé : { $message }
common-errors-KUBERNETES_MISSING = kubectl est introuvable sur cet ordinateur. Installez-le, puis réessayez.
common-errors-KUBERNETES_UNAVAILABLE = Le cluster ne répond pas.
common-errors-KUBERNETES_FORBIDDEN = Le cluster refuse l’accès à votre compte.
common-errors-KUBERNETES_REFUSED = kubectl a refusé : { $message }
common-errors-FORGE_UNAVAILABLE = Le serveur ne répond pas.
common-errors-FORGE_NOT_FOUND = Ce dépôt n’existe pas, ou votre compte ne le voit pas.
common-errors-FORGE_FORBIDDEN = Votre compte ne peut pas lire ceci.
common-errors-SYNC_FOLDER = Le dossier partagé est inaccessible ou protégé en écriture. Son disque est-il branché ?
common-errors-SYNC_KEY = Cette clé n’ouvre pas les fichiers de ce dossier.
common-errors-SYNC_TOO_LARGE = Il y a trop de données à synchroniser dans un seul fichier.
common-errors-FORGE_ACCOUNT_NEEDED = Connectez un compte pour lire ceci.
common-errors-FORGE_EXPIRED = La connexion a expiré. Connectez à nouveau le compte.
common-errors-FORGE_LIMITED = Trop de questions ont été posées. Réessayez dans quelques minutes.
common-errors-FORGE_APP_REFUSED = Le serveur ne connaît pas cette application, ou ne la laisse pas se connecter ainsi.
common-errors-FORGE_CODE_EXPIRED = Le code a expiré. Recommencez.
common-errors-FORGE_DENIED = La connexion a été refusée dans le navigateur.
common-errors-REQUEST_UNREACHABLE = Le serveur est injoignable.
common-errors-REQUEST_CERTIFICATE = La connexion sécurisée a échoué : le certificat du serveur n’est pas approuvé.
common-errors-REQUEST_TIMEOUT = Le serveur n’a pas répondu à temps.
common-errors-REQUEST_DESCRIPTION_INVALID = Ce fichier n’est pas une description OpenAPI que NEXORA peut lire.
