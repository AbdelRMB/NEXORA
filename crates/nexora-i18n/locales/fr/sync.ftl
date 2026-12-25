sync-title = Synchronisation
sync-mine = Vos ordinateurs
sync-mineAbout = Les tâches, les notes, les snippets et les paramètres restent les mêmes sur chacun. Ils passent par un dossier que vous partagez déjà, sur OneDrive ou un lecteur réseau, chiffrés avec une clé que seuls vos ordinateurs ont.
sync-teams = Équipes
sync-teamsAbout = Un dossier partagé avec d’autres personnes. Seuls y vont les notes, les snippets et les espaces de travail que vous partagez depuis leur menu.
sync-mineAdd = Synchroniser cet ordinateur
sync-teamAdd = Ajouter une équipe
sync-teamName = Nom de l’équipe
sync-folder = Dossier partagé
sync-choose = Choisir…
sync-folderHint = NEXORA y crée son propre dossier et ne touche à rien d’autre.
sync-key = Clé
sync-keyHint = Copiez-la depuis un ordinateur qui utilise déjà ce dossier. Laissez vide sur le premier : NEXORA crée une nouvelle clé.
sync-go = Synchroniser
sync-cancel = Annuler
sync-started = Synchronisation commencée. Copiez la clé sur les autres ordinateurs.
sync-joined = Cet ordinateur est synchronisé
sync-wrongName = Un nom de 100 caractères au plus.
sync-wrongFolder = Ce dossier n’existe pas.
sync-takenFolder = Ce dossier est déjà utilisé ici.
sync-wrongKey = Ce n’est pas une clé de NEXORA. Est-elle complète ?
sync-needsKey = Ce dossier est déjà utilisé avec une autre clé : copiez-la depuis l’un de ses ordinateurs.
sync-now = Synchroniser maintenant
sync-copyKey = Copier la clé
sync-keyCopied = Clé copiée. Qui la possède avec le dossier peut tout lire : ne la laissez pas dans un message.
sync-never = Jamais synchronisé
sync-last = Synchronisé { $when }
sync-devices = Autres ordinateurs
sync-alone = Aucun autre ordinateur pour l’instant. Copiez la clé, puis ajoutez ce dossier sur l’autre.
sync-deviceSeen = dernier changement { $when }
sync-leave = Arrêter
sync-leaveTitle = Arrêter la synchronisation de ce dossier ?
sync-leaveDescription = Vos données restent sur cet ordinateur et sur les autres. Cet ordinateur oublie la clé : copiez-la d’abord si aucun autre ne l’a.
sync-forget = Retirer
sync-forgetTitle = Retirer { $name } ?
sync-forgetDescription = Son fichier est retiré du dossier. Il revient si cet ordinateur synchronise encore.
sync-share = Partager avec { $name }
sync-unshare = Ne plus partager avec { $name }
sync-shared = Partagé avec l’équipe
sync-unshared = N’est plus partagé. Chacun garde sa copie.
sync-refused =
    { $count ->
        [one] { $count } changement d’un autre ordinateur n’a pas pu être écrit ici. NEXORA est-il à jour ?
       *[other] { $count } changements d’autres ordinateurs n’ont pas pu être écrits ici. NEXORA est-il à jour ?
    }
