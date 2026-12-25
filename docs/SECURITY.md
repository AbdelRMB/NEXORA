# Sécurité — mesures implémentées

Ce document décrit les protections **réellement en place**. La politique de signalement des vulnérabilités est dans [../SECURITY.md](../SECURITY.md) ; les exigences prévues sont dans le README (section 18).

NEXORA est un seul processus natif : sans WebView ni IPC, il n'y a ni méthode exposée à du JavaScript, ni port réseau local. Les vues appellent directement les domaines, qui valident toutes leurs entrées.

## Modèle de menaces

Revu le 2026-12-25 (méthode STRIDE).

**À protéger** : les jetons et clés (GitHub, Gemini, variables secrètes), le code et les fichiers des projets, la base locale (notes, tâches, historique), l'ordinateur lui-même (aucun programme lancé sans que l'utilisateur le veuille).

**Contre qui** : l'auteur d'un dépôt cloné ou d'une archive décompressée ; l'auteur d'un texte affiché (issue, pull request, commit, nom de fichier ou de branche) ; quelqu'un sur le réseau ; un serveur de mises à jour compromis ; l'auteur d'un fichier importé. Un programme malveillant qui tourne déjà avec le compte de l'utilisateur est **hors périmètre** : il peut lire tout ce que NEXORA lit.

| Surface | Menace | Parade | Risque restant |
|---|---|---|---|
| Dépôt lu en arrière-plan | **Élévation** : un programme nommé par `.git/config` s'exécute à la lecture | Programmes du dépôt neutralisés pour les lectures et le fetch automatique ([détail](#dépôts-piégés)) | Un dépôt peut nommer un partage réseau (`core.excludesFile`, `core.worktree`) que Git ouvrirait : Windows enverrait alors une empreinte du compte. **Accepté** : Git fait de même dans un terminal |
| Commande demandée sur un dépôt (commit, checkout, pull) | **Élévation** par un hook ou un filtre | Aucune : c'est le comportement de Git, voulu par l'utilisateur | **Accepté**. Un dépôt décompressé d'une archive doit être de confiance avant d'y travailler |
| Commandes d'un projet (`package.json`, `Makefile`…) | **Élévation** | Consentement par commande, lié à l'empreinte de son texte | Le contenu du script lancé peut changer sans que la commande change |
| Serveurs de langage | **Élévation** : ils peuvent compiler le projet | Accord demandé projet par projet, programme jamais pris dans le dépôt | Après l'accord, le serveur a les droits de l'utilisateur |
| Markdown, issues, messages, noms | **Usurpation** (lien trompeur, texte retourné), **exécution** | Aucun HTML ni image distante ; liens `http`, `https`, `mailto` ; adresse montrée avant ouverture ; caractères qui retournent un texte rendus visibles dans les libellés | Un texte peut toujours mentir. L'éditeur montre le texte tel quel |
| Chemins reçus des vues, des dépôts et des imports | **Altération** et **divulgation** hors du projet | `pathguard` : traversée, liens, jonctions, périphériques, flux NTFS, UNC | Course entre la vérification et l'ouverture par un programme local : hors périmètre |
| API GitHub | **Interception**, **usurpation** | HTTPS vérifié, jeton envoyé seulement à l'API du serveur choisi (`api.github.com` par défaut), jamais écrit en dehors du coffre | Une extension du navigateur ou un proxy d'entreprise approuvé par Windows voit la connexion |
| Mises à jour | **Altération** de l'installateur | Manifeste signé (ed25519), empreinte vérifiée deux fois, HTTPS sans redirection | Vol de la clé de publication. L'installateur n'est pas encore signé Authenticode |
| Terminal | **Altération** par des séquences de contrôle | Ni lecture ni écriture du presse-papiers par les programmes, collage de plusieurs lignes confirmé | La sortie restaurée est gardée en clair dans la base (désactivable) |
| Base, logs, diagnostic, exports | **Divulgation** | Aucun secret écrit, masquage des logs, dossier personnel masqué dans le diagnostic | Notes, tâches et historique sont en clair, protégés par les droits du profil Windows |
| Scan des disques | **Déni de service**, rappel de fichiers en ligne | Lecture seule, exclusions, boucles détectées, ralenti sur batterie | – |
| Actions de l'utilisateur | **Répudiation** | Journal des opérations Git ; rien n'est envoyé | Sans objet pour un outil personnel |

## Entrées venues de l'extérieur

Chaque entrée est vérifiée par le domaine qui la reçoit, quel que soit l'écran qui l'envoie. Aucune fonction ne lit un fichier quelconque ni ne lance une commande quelconque.

| Entrée | Reçue par | Vérification |
|---|---|---|
| Sorties et configuration de Git | `nexora-git` | Parseurs bornés, tests `fuzz_*` |
| Réponses de GitHub, journaux d'Actions | `nexora-github` | Types stricts, tailles limitées, séquences ANSI interprétées sans terminal |
| Manifeste de mise à jour | `nexora-updates` | Signature avant toute lecture du contenu, tests `fuzz_*` |
| Fichiers d'un projet | `nexora-files` | `pathguard`, taille limitée, encodage détecté |
| `package.json`, `Cargo.toml`, `.env`… | `nexora-projects`, `nexora-environments` | Taille limitée, tests `fuzz_*` |
| Messages d'un serveur de langage | `nexora-lsp` | Taille limitée, modifications hors du projet refusées |
| Sortie des terminaux, liens, chemins | `nexora-terminal` | Tests `fuzz_*` ; un chemin doit exister |
| Fichiers importés (paramètres, espaces, snippets, notes) | `nexora-settings`, `nexora-workspaces`, `nexora-snippets`, `nexora-notes` | Version, types et bornes vérifiés, aperçu avant l'import des paramètres ; ni chemin ni ligne de commande importés avec les paramètres |
| Fichiers et manifests d'extension | `nexora-plugins` | Taille limitée, signature vérifiée avant toute lecture du contenu, schéma, champs inconnus refusés, permissions connues seulement |
| Messages d'une extension | `nexora-plugins`, `nexora-app` (`plugins`) | Taille limitée, types stricts, permission contrôlée à chaque demande, caractères invisibles et de direction retirés |
| Fichiers d'état JSON (disposition, onglets) | `nexora-app` | Remis en ordre ou ignorés, tests `fuzz_*` |
| Presse-papiers | Champ ou terminal qui reçoit le texte | Collage de plusieurs lignes confirmé dans un terminal |

## Exécution de programmes

Tout programme externe est lancé par `nexora-process` :

- aucun shell : le programme est résolu en chemin absolu et les arguments sont passés séparément ; un programme trouvé seulement dans le dossier courant est refusé, ainsi que les fichiers `.bat` et `.cmd` (Windows les exécuterait par `cmd.exe`, qui interpréterait leurs arguments) ;
- aucune fenêtre console ;
- le processus démarre suspendu, est placé dans un Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) puis relancé : aucun processus enfant ne peut échapper à l'annulation ;
- délai, taille de sortie (16 Mo par flux) et concurrence bornés ; environnement minimal possible ; le log contient le nom du programme et le nombre d'arguments, jamais leur valeur.

Les appelants placent `--` avant tout chemin fourni par l'utilisateur et valident les références Git.

### Terminal

Le terminal est le seul endroit où l'utilisateur fait exécuter ce qu'il veut, par le shell qu'il a choisi. Le reste est borné :

- Un terminal ne lance qu'un shell détecté par NEXORA (ou le shell personnalisé des paramètres : chemin absolu d'un `.exe` ou `.com` existant), avec ses arguments fixes plus, éventuellement, ceux d'un **profil enregistré** ; l'interface transmet des identifiants (shell, projet, profil, commande), un titre et une taille, jamais un chemin ou un argument à lancer directement ;
- le dossier d'un terminal est le dossier personnel, celui d'un projet du catalogue, ou celui d'un profil : un sous-dossier de profil ou de commande est relatif au projet et vérifié par `pathguard` (ni `..`, ni lien qui sort du projet) ; un dossier personnalisé doit exister ; les variables d'un profil ont des noms validés et ne doivent pas contenir de secret (l'interface le rappelle) ;
- **consentement** : aucune commande n'est exécutée sans clic. Une commande enregistrée ne s'exécute sans dialogue que si l'empreinte SHA-256 de son texte a été approuvée (« Run and don't ask again ») ; modifier le texte efface l'approbation. Une commande détectée dans les fichiers du projet (`package.json`, `Makefile`, `Taskfile.yml`…) demande l'accord à chaque exécution et ne peut pas être retenue. Le backend refuse toute exécution non approuvée (`TERMINAL_CONSENT_REQUIRED`), quel que soit le frontend. Les commandes contenant un saut de ligne sont refusées ;
- la **commande de démarrage** d'un profil n'est saisie qu'après approbation de son empreinte ; la restauration au démarrage ne relance aucune commande (un terminal ouvert par une commande n'est pas restauré) et ne saisit les commandes de démarrage approuvées que si `terminal.runStartupOnRestore` est activé (désactivé par défaut) ;
- la sortie des terminaux restaurés (option activée par défaut, désactivable) est enregistrée dans la base locale, sans filtrage : un mot de passe affiché dans un terminal peut s'y retrouver. Les mots de passe tapés au clavier ne sont pas affichés par les shells et ne sont donc pas enregistrés ;
- les suggestions de commandes et de profils lisent seulement quelques fichiers du projet (`package.json`, `go.mod`, `Cargo.toml`, Compose, `Taskfile.yml`, `Makefile`, `pyproject.toml`), sans rien exécuter ;
- le pseudo-terminal (`nexora-process`) démarre le programme suspendu dans un Job Object `KILL_ON_JOB_CLOSE` : le shell et tous ses descendants meurent à la fermeture du terminal, à l'arrêt de NEXORA et si NEXORA plante ; les handles standard de NEXORA ne sont pas transmis ;
- la saisie et la sortie restent dans le processus de NEXORA (aucun port réseau, rien n'est joignable depuis un autre processus) ; le tampon de sortie reste en mémoire et disparaît avec le terminal ; les programmes ne peuvent ni lire ni écrire le presse-papiers ;
- la sortie et la saisie ne sont jamais écrites dans les logs ;
- les liens de la sortie ne s'ouvrent que s'ils sont en `http` ou `https` ; un collage de plusieurs lignes demande une confirmation (option activée par défaut) ;
- un chemin ouvert depuis la sortie (`Ctrl`+clic) doit exister (`pathguard`) ; rien n'est jamais exécuté : un fichier s'ouvre dans l'éditeur détecté (son `.exe`, jamais un script `.cmd`, que `cmd.exe` interpréterait), sinon le fichier ou le dossier est montré dans l'Explorateur.

### Serveurs de langage

- un serveur peut lancer du code du projet (scripts de compilation, outils locaux) : aucun ne démarre avant l'accord de l'utilisateur, demandé et gardé projet par projet, jamais exporté ;
- le programme vient du `PATH` ou des paramètres de l'utilisateur, jamais du dépôt, et n'est jamais téléchargé ;
- il est arrêté avec tout son arbre de processus quand il ne sert plus ou quand NEXORA se ferme ;
- ses réponses sont lues comme du contenu externe : tailles limitées, parties illisibles ignorées.

### GitHub

- **Jeton** : il est gardé uniquement dans le coffre système (`github:<id du compte>`). Il n'apparaît ni en base, ni dans les logs, ni dans les événements, ni dans l'interface ; des tests le vérifient. Le client l'injecte seulement dans l'en-tête `Authorization`, et les erreurs réseau sont réduites à leur nature.
- **Validation** : un jeton saisi est validé (`GET /user`) avant d'être enregistré. Un refus ne touche pas au compte déjà connecté.
- **Déconnexion** : elle supprime le jeton, le compte et le cache.
- **Serveur GitHub Enterprise** : un seul serveur à la fois, en HTTPS. En changer supprime d'abord les jetons de tous les comptes : aucun jeton ne part vers un autre serveur que le sien.
- **Entrées** : noms de propriétaires et de dépôts validés avant d'entrer dans une URL ; URL de clonage limitées à https, ssh et `utilisateur@hôte:chemin` (chemins locaux, `file:` et `ext::` refusés) ; alias SSH résolus par `ssh -G` (aucune connexion), nom d'alias validé.
- **Liens et images** : les liens vers github.com ou le serveur choisi s'ouvrent après une confirmation qui montre l'adresse.

### Opérations Git

Les sous-modules ne sont téléchargés qu'à la demande de l'utilisateur, qui voit leur adresse. `--checkout` écarte la commande qu'une configuration peut nommer (`submodule.<nom>.update = !…`), et un sous-module cloné depuis un chemin local est refusé : par Git dès 2.38.1, par `protocol.file.allow=user` avant.

Les chemins reçus de l'interface sont relatifs au dépôt (refus des chemins absolus et de `..`), passés après `--` ou par l'entrée standard avec `GIT_LITERAL_PATHSPECS=1`. Les noms de branches, de remotes et de références sont validés avant Git ; le message de commit passe par l'entrée standard. Les écritures d'un dépôt sont sérialisées. Les opérations destructrices (annulation des modifications, suppression d'une branche non fusionnée ou distante, push forcé, suppression d'un stash) demandent une confirmation qui en décrit les conséquences ; le push forcé n'existe qu'en `--force-with-lease` et exige de taper le nom de la branche. Les fichiers non suivis annulés vont à la corbeille ; une copie des fichiers suivis dont on annule les modifications est gardée dans `<données>/discarded/` (64 Mo au plus par annulation). La suppression d'une branche distante exige la saisie de son nom. Aucune demande d'identifiants dans un terminal invisible ; les identifiants écrits dans les URL sont masqués dans les messages et les logs. Les images d'un diff ne sont rendues qu'après reconnaissance de leur format (SVG exclu).

### Dépôts piégés

Un dépôt décompressé d'une archive apporte sa propre `.git/config`, où plusieurs clés nomment un programme que Git lance sur un simple `status`. NEXORA lit les dépôts avant que l'utilisateur ne les regarde : ces programmes sont donc neutralisés pour **toutes les lectures** et pour le **fetch automatique** (`nexora-git`, module `guard`).

- Toujours : `core.fsmonitor` vide, pas de pager, `--no-ext-diff`, `--no-textconv`, sous-modules non parcourus (ils ont leur propre configuration), aucun verrou pris.
- Si la configuration du dépôt, ses fichiers inclus compris, nomme un filtre, un pilote de fusion, `core.sshCommand`, `core.gitProxy`, `gpg.program`, un assistant d'identifiants ou un protocole autorisé : la valeur est remplacée par une valeur sans effet. La configuration **de l'utilisateur** et Git LFS sont gardés.
- `remote.<nom>.uploadpack` ne peut pas être remplacé (Git garde la première valeur) : le fetch automatique, et la lecture d'un clone partiel, sont refusés avec `GIT_UNSAFE_CONFIG`.
- Fetch automatique : aucun hook, aucune maintenance, aucun sous-module.
- `safe.directory` est respecté : un dépôt d'un autre utilisateur est refusé (`GIT_DUBIOUS_OWNERSHIP`), jamais ajouté tout seul.

Les commandes demandées par l'utilisateur gardent les hooks et les filtres du dépôt, comme dans un terminal. Conséquence visible : un filtre local autre que Git LFS n'est pas appliqué aux lectures, et ses fichiers peuvent alors paraître modifiés.

### Éditeurs et programmes détachés

L'ouverture d'un projet ou d'un chemin cliqué dans le terminal ne lance qu'un éditeur détecté à son emplacement d'installation, ou la commande personnalisée des paramètres (chemin absolu d'un `.exe`), sur le dossier d'un projet connu ou un fichier existant, avec des arguments séparés. Un programme qui doit survivre à NEXORA (un éditeur) démarre sans console, hors Job Object, et seulement s'il s'agit du chemin absolu d'un `.exe` existant.

### Git et identifiants

Aucune commande Git ne peut attendre des identifiants : `GIT_TERMINAL_PROMPT=0`, `GIT_ASKPASS=""`, `SSH_ASKPASS=""` et `SSH_ASKPASS_REQUIRE=never` (un `GIT_ASKPASS` hérité, comme celui que VS Code définit dans ses terminaux, faisait attendre Git 88 s). Les identifiants ne viennent que du gestionnaire d'identifiants configuré (Git Credential Manager).

## Chemins

`pathguard` (`nexora-core`) valide tout chemin reçu de l'extérieur : chemin absolu obligatoire, refus des octets NUL, des espaces de noms de périphériques Windows (`\\.\`, `\\?\`), des noms réservés (`CON`, `NUL`, `COM1`…), des flux de données alternatifs NTFS et des noms finissant par un espace ou un point. `Guard.Resolve` résout les liens symboliques et les jonctions avant de vérifier que la cible reste dans une racine autorisée. Un test de fuzzing (`FuzzPathGuard`) vérifie qu'aucune entrée acceptée ne sort de la racine.

## Secrets

- Stockés uniquement dans le coffre du système (`nexora-secrets`, Gestionnaire d'identifiants Windows) ; si le coffre est indisponible, l'opération échoue (`SECRET_STORE_UNAVAILABLE`) : jamais de repli en clair.
- *Paramètres › Confidentialité* supprime tous les secrets de l’application ; la réinitialisation aussi. Le désinstallateur aussi, si l’utilisateur coche « Supprimer aussi mes données ».
- La base, les événements et les logs ne contiennent jamais de secret. Le type `Secret` ne s'affiche jamais (`***`).
- Tous les logs passent par le masquage, qui remplace les tokens GitHub, les en-têtes `Authorization`, les jetons `Bearer`, les clés privées et les identifiants dans les URL. Un test vérifie qu'aucun token d'un corpus d'exemples n'apparaît dans la sortie.

## Version portable

- Ses données sont lisibles par quiconque a le support qui les porte : aucun chiffrement propre.
- Les jetons n'y sont jamais : ils sont dans le coffre de Windows, sous un autre nom que ceux de NEXORA installé.

## Liens `nexora://`

- N’importe quelle page web peut ouvrir un tel lien : il ne fait que montrer une page. Aucun lien ne lance, ne modifie ni n’ouvre un fichier.
- Le chemin est lu par `Route::parse` (pages connues, identifiant de projet UUID), 256 caractères au plus ; tout le reste est ignoré.
- La commande enregistrée est `nexora.exe --open "%1"` : rien de ce qui suit `--open` n’est une option, donc un guillemet glissé dans le lien ne peut pas en ajouter une. `--uninstall-cleanup` n’est accepté que seul.

## Découverte des projets

- Lecture seule : aucun dossier parcouru n'est modifié ; seuls de petits fichiers de métadonnées (`HEAD`, `config` d'un dépôt, `package.json` jusqu'à 1 Mo) sont lus.
- Un fichier à la demande (OneDrive, attributs *recall*) n'est jamais ouvert : ses attributs sont lus dans la liste du dossier.
- Les liens symboliques et les jonctions ne sont pas suivis par défaut ; s'ils le sont, les boucles sont détectées.
- Accès refusé : compté et ignoré ; jamais d'élévation de privilèges.
- Les remotes sont enregistrés sans identifiants (`https://user:token@…` devient `https://…`) ; aucun programme n'est lancé (`git` n'est pas utilisé).
- Les chemins saisis (racines, projet ajouté, exclusions) passent par `pathguard`.
- Suppression d'un projet du disque : identifiant d'un projet connu uniquement, jamais un chemin libre ; envoi à la Corbeille (Windows demande avant toute suppression définitive) ; refus des disques entiers, du dossier utilisateur et de ses parents, des dossiers de NEXORA, des liens et jonctions, et d'un dossier trouvé par le scan qui n'est pas un dépôt Git ; confirmation par saisie du nom du projet dans l'interface.

### Travail en arrière-plan

- La vérification des projets, la surveillance (`notify`) et le calcul du langage ne font que lire : noms de fichiers, petits fichiers de métadonnées (`HEAD`, `config`, `.gitmodules`, manifestes de 1 Mo au plus). L'échantillon du langage n'ouvre aucun fichier (pas de téléchargement de fichier à la demande).
- Les chemins lus dans `.gitmodules`, `go.work`, `Cargo.toml`, `pnpm-workspace.yaml`… sont confinés au projet (`..` et chemins absolus ignorés).
- Les règles d'exclusion de l'utilisateur sont validées (type, longueur, chemin absolu par `pathguard`, glob compilé) ; « Show again » n'accepte qu'une clé de chemin masqué existante.

## Base de données

- Sauvegardes : la restauration ne prend qu'un nom de fichier du dossier des sauvegardes (motif `nexora-<type>-<date>.db`, aucun séparateur), jamais un chemin ; elle ne remplace la base qu'au démarrage suivant, base fermée, et garde la base remplacée dans le dossier des sauvegardes.
- Sauvegarde (`VACUUM INTO`) avant toute migration d'une base existante ; une base plus récente que l'application n'est jamais modifiée.
- Connexions de lecture en `query_only`.

## Contenu affiché

Markdown, données de GitHub, messages de commit et noms de fichiers sont affichés comme du texte par GPUI : aucun HTML n'est interprété, aucun script ne peut s'exécuter. Les liens ne s'ouvrent que vers des adresses vérifiées, après confirmation pour les liens externes.

## Application Windows

- Jamais d'élévation de privilèges à l'exécution ; l'installateur demande les droits d'administrateur seulement pour une installation dans `Program Files` (`--user` : sans droits).
- Instance unique : une seconde instance met la première au premier plan puis se ferme.
- Mises à jour ([UPDATES.md](./UPDATES.md), [ADR-0013](./adr/0013-mises-a-jour.md)) : adresse du serveur fixée à la compilation, HTTPS obligatoire et aucune redirection suivie ; manifeste signé en ed25519 (vérification stricte, clé publique embarquée, clé privée dans le coffre de Windows du poste de publication et dans une copie de secours hors du dépôt) ; installateur plafonné à la taille annoncée, empreinte SHA-256 vérifiée après le téléchargement puis juste avant le lancement ; nom de fichier sans dossier ; installateur lancé avec des options fixes (`/S /UPDATE`), sauvegarde de la base avant ; seule une installation pour tous les utilisateurs demande l'élévation, et NEXORA redémarre sans élévation.
- Dossiers de données créés avec des droits réservés à l'utilisateur.
- `unsafe` confiné à `nexora-platform`, chaque bloc justifié (`undocumented_unsafe_blocks`) ; `unsafe_code = "deny"` partout ailleurs (vérifié par `cargo xtask check-layers`).

## Configuration

Le fichier `.env` local (jamais versionné) n'est lu que par les builds de développement de l'application, sans écraser une variable déjà définie, et par `cargo xtask` pour deux variables de build, `NEXORA_GITHUB_CLIENT_ID` (identifiant public de l'OAuth App) et `NEXORA_UPDATE_URL` (adresse publique du serveur de mises à jour). Une version release ne lit jamais `.env`.

Assistant de commit : le patch indexé est envoyé à la demande (bouton ✨ du formulaire de commit) à l'API Gemini de Google avec la clé de l'utilisateur, en HTTPS et sans redirection. Les fichiers qui peuvent contenir des identifiants (`.env`, clés privées, certificats, jetons de gestionnaires de paquets) en sont retirés et le patch est coupé à 64 Kio ; ni le patch ni la réponse ne sont journalisés. Avec une clé gratuite, Google peut utiliser ce contenu pour améliorer ses produits : les paramètres le disent. La clé est dans le coffre du système, jamais en base, dans les logs (motifs masqués par `redact`) ni affichée de nouveau. Sans clé, rien n'est envoyé.

Résumé d'un commit et explication d'une sortie de terminal : le texte exact est montré d'abord, coupé à 64 Kio, et ne part qu'après l'appui sur *Envoyer*, à chaque fois. Le patch passe par le même filtre des fichiers sensibles ; les secrets de forme connue (jetons, en-têtes d'autorisation, clés privées, identifiants d'une URL) sont masqués, dans un patch comme dans une sortie. Un secret d'une autre forme n'est pas reconnu : d'où la relecture. Sans clé, rien n'est lu. La réponse est du Markdown affiché comme tout contenu externe, et aucune commande proposée n'est lancée.

Vérification des dépendances : après accord (`privacy.checkDependencies`) et à la demande, les noms et versions des paquets publics partent vers `api.deps.dev`, en HTTPS et sans redirection. Les paquets du projet, locaux, d'un dépôt Git ou d'un registre nommé par `.npmrc`, `Cargo.toml`, `requirements.txt`, `pyproject.toml` ou `pom.xml` ne sont jamais demandés ; un registre privé configuré ailleurs (variable d'environnement, configuration de l'utilisateur) n'est pas vu. Les titres reçus sont bornés et la page d'une faille est ouverte à une adresse construite par NEXORA.

Requêtes HTTP : une requête ne part que sur un clic, vers l'adresse écrite, en `http` ou `https`, certificats vérifiés. Les redirections ne sont pas suivies : les en-têtes, secrets compris, ne vont que là où l'utilisateur les envoie. Les valeurs des variables viennent du coffre au moment de l'envoi, ne sont ni enregistrées ni journalisées, et un secret écrit en clair dans un en-tête connu ou dans l'adresse est refusé à l'enregistrement ; dans un corps ou un en-tête inconnu, il n'est pas reconnu. La réponse est affichée comme du texte, jamais exécutée ni gardée. Une description OpenAPI est lue sans accès au réseau ni à un autre fichier.

Docker : le module est désactivé par défaut. Activé, il parle au moteur de cet ordinateur par son canal nommé, ouvert au niveau « identification » : le programme qui écoute ne peut pas agir au nom de l'utilisateur. Seules des questions fixes sont posées, avec des identifiants vérifiés (hexadécimal) ; NEXORA ne crée pas de conteneur, n'exécute rien dedans et ne force aucune suppression. Les journaux sont affichés comme du texte, sans séquences de terminal, et ne sont pas gardés.

Kubernetes : le module est désactivé par défaut. Activé, il lance le `kubectl` de l'utilisateur avec quatre commandes fixes, qui ne font que lire (`config get-contexts`, `config current-context`, `get pods`, `logs`). Le contexte et le namespace ne sont donnés que comme valeur d'une option, le nom d'un pod est vérifié. NEXORA ne lit pas la configuration de `kubectl` et ne voit pas ses secrets ; `kubectl` peut lancer le programme de connexion que cette configuration nomme, d'où l'absence de toute demande avant le choix d'un contexte. Les journaux sont affichés comme du texte et ne sont pas gardés.

Synchronisation : rien n'est envoyé tant que l'utilisateur n'a pas choisi un dossier. Chaque ordinateur y écrit un seul fichier, chiffré et authentifié (XChaCha20-Poly1305, nonce aléatoire à chaque écriture) avec une clé aléatoire de 256 bits. La clé est dans le coffre de Windows, copiée seulement à la demande, jamais en base ni dans les logs. Le dossier révèle le nombre d'ordinateurs, la taille des fichiers et leurs dates ; les noms des ordinateurs sont chiffrés. Qui possède la clé et le dossier lit et modifie tout : il n'y a ni droits par membre, ni révocation (il faut un nouveau dossier et une nouvelle clé). Les secrets, les variables d'environnement, les chemins et les lignes de commande des paramètres ne partent jamais, et ce qui arrive est validé par le domaine qui le reçoit.

GitLab et Bitbucket : le module est désactivé par défaut et ne fait que lire. Un jeton n'est envoyé qu'au serveur pour lequel il a été obtenu, en HTTPS, et aucune redirection n'est suivie. NEXORA demande à GitLab le seul scope `read_api` ; pour Bitbucket, les droits sont ceux que l'utilisateur donne à son consumer. Jetons et secrets sont dans le coffre (`forge:<serveur>`). Le nom d'un serveur, d'un groupe ou d'un dépôt est vérifié avant d'entrer dans une adresse. La page d'approbation ouverte est toujours une page du serveur demandé.

Bases de données : le module est désactivé par défaut. Le mot de passe est dans le coffre du système ; il n'est renvoyé ni à un autre serveur, ni au même sans chiffrement, sans être saisi à nouveau. Une connexion est en lecture seule tant que l'utilisateur ne l'autorise pas à modifier : c'est une protection contre les erreurs, pas contre une fonction du serveur qui agit hors des transactions ; un compte limité reste la vraie barrière. Une seule instruction est acceptée à la fois, pour qu'une première ne lève pas cette protection. Un fichier SQLite est ouvert en mode défensif, sans confiance dans son schéma, et une copie vers un autre fichier (`VACUUM INTO`) est refusée en lecture seule. Sans TLS, un serveur malveillant peut demander le mot de passe en clair : à réserver à cet ordinateur ou à un réseau sûr. Les requêtes et les lignes ne sont ni enregistrées ni journalisées.

Extensions installées : leur code est interprété (WebAssembly, `wasmi`), sans aucun accès au système, avec une mémoire, un calcul et un nombre de demandes bornés. L'application ne rappelle jamais ce code pendant qu'il attend une réponse. Il n'obtient que ce que ses permissions, acceptées une à une par l'utilisateur, permettent. Limites connues : l'interpréteur est dans le processus de NEXORA, une faille de `wasmi` en sortirait ; la signature relie les versions d'un même auteur sans dire qui il est ; une extension qui a `files:read:project` et `network:<domaine>` peut envoyer les fichiers des projets à ce domaine, d'où la mention « sensible » dans la demande d'accord. Les fichiers dont le nom annonce un secret lui restent fermés, pas un secret écrit dans un fichier ordinaire.

Serveurs locaux : la ligne de commande des programmes qui écoutent un port est lue sans élévation (`PROCESS_QUERY_LIMITED_INFORMATION`) pour trouver leur projet, et peut contenir un secret : elle est comparée en mémoire puis oubliée. Un arrêt demande une confirmation et vise un processus de la liste, vérifié par son heure de démarrage : un identifiant repris par un autre programme est refusé.

## Chaîne d'approvisionnement

- `cargo deny` : licences acceptées, failles RustSec, sources autorisées, crates interdits ; `cargo audit` chaque semaine.
- GPUI (Apache-2.0) n'est pas en version 1.0 : sa version est figée dans `Cargo.lock` et chaque montée de version passe par `cargo deny` et les tests de l'interface.
- Tests de propriétés chaque nuit (`fuzz.yml`), analyse de secrets `gitleaks`, mises à jour Dependabot (délai de 7 jours pour Cargo).

## Revue de la version Rust (R12, MIG-132)

Revue du 2026-12-18, faite sur le code et par les outils :

| Point | Vérification | Résultat |
|---|---|---|
| `unsafe` | `unsafe_code = "deny"` dans tout le workspace, levé par `nexora-platform` seul ; lint `undocumented_unsafe_blocks` en refus : chaque bloc porte son commentaire `SAFETY` | 82 emplois de `unsafe`, tous dans `nexora-platform` (coffre, fichiers, instance unique, jonctions, clavier, langue, alimentation, priorité, arbre de processus, ConPTY, shell, système) |
| Exécution de processus | `std::process::Command` utilisé par `nexora-process` seul ; ConPTY (`CreateProcessW`) par `nexora-platform` seul ; Git par un constructeur à arguments séparés | Références validées (`validate_ref`), empreintes de commit vérifiées (`is_hash`), URL de clone vérifiées, chemins utilisateur après `--` ou par `--pathspec-from-file` |
| Chemins | Écritures de l'application : fichiers d'état sous le dossier de données, fichiers des modèles GitHub sous le dossier créé ; ouverture dans l'éditeur par `pathguard` | Aucun chemin externe écrit sans garde |
| Secrets | Jeton GitHub dans le coffre seulement ; `Debug` des types qui le portent masqué ; jetons masqués dans les logs (test) | Conforme |
| Consentement | Commandes enregistrées et de démarrage approuvées par empreinte SHA-256 du texte | Conforme |
| Markdown | HTML brut ignoré, images non chargées, liens `http`, `https` et `mailto` seulement | Conforme |
| Liens externes | Liens vers GitHub confirmés avant ouverture (`https` vers `github.com` ou le serveur choisi seulement) ; liens du terminal `http` et `https` seulement, au clic | **Corrigé** : le bouton « Ouvrir sur GitHub » de la vue d'ensemble d'un projet ouvrait l'adresse sans confirmation |
| Arguments des profils | Découpage comme le runtime C et citation inverse | **Corrigé** : le découpage coupait aussi sur les espaces Unicode (U+0085, U+00A0…) ; seuls l'espace et la tabulation séparent désormais les arguments, comme sous Windows |

**Dépendances** : `cargo deny check` sans erreur (failles, licences, sources) ; `cargo audit` : aucune faille, trois crates signalées comme non maintenues, toutes indirectes : `bincode` 1 (par `syntect`), `paste` et `ttf-parser` (par GPUI). Aucune n'a de remplacement possible sans changer `syntect` ou GPUI ; elles sont suivies par l'audit hebdomadaire.

**Fuzzing** : tests de propriétés (`proptest`) nommés `fuzz_*` sur toutes les entrées venues de l'extérieur : sortie du terminal (liens et chemins), Markdown, adresses des remotes Git, configuration Git, adresses GitHub à ouvrir, lignes de commande des profils (découpage, et aller-retour citation puis découpage). Ils tournent à 256 cas dans les tests, et à 200 000 cas chaque nuit (`.github/workflows/fuzz.yml`). `cargo fuzz` n'est pas utilisé : il demande une chaîne nightly et son support de Windows est partiel.

## Audit du 2026-12-25 (SEC-001 à SEC-010)

| Point | Vérification | Résultat |
|---|---|---|
| Programmes | `cargo xtask check-layers` refuse `std::process::Command` hors de `nexora-process` | Conforme |
| Dépôts piégés | Douze clés qui nomment un programme, essayées sur neuf lectures avec un vrai Git ; sous-module, fichier inclus, hook et serveur du fetch automatique | **Corrigé** : `core.fsmonitor`, `textconv`, les filtres et les pilotes de fusion d'un dépôt s'exécutaient à la lecture |
| Chemins | Treize chemins hostiles (traversée, jonction, UNC, périphérique, flux NTFS, nom réservé, octet NUL) sur les 26 fonctions des fichiers, de Git et des environnements qui reçoivent un chemin | Conforme. `git add` suit une jonction comme un dossier ordinaire ; l'annulation, qui supprime, la refuse |
| Secrets | Quatre secrets donnés à l'application, puis cherchés dans la base, les logs, les sauvegardes, le diagnostic, les exports et les événements | Conforme |
| Contenu affiché | Caractères Unicode qui retournent un texte (`U+202E`…) | **Corrigé** : rendus visibles dans les libellés, les confirmations et les noms de fichiers |
| Scan | Contenu et dates d'une arborescence comparés avant et après | Conforme : rien n'est écrit. Le rappel d'un fichier en ligne et l'absence d'élévation sont vérifiés sur le code, pas sur un vrai OneDrive |
| Données locales | Droits du dossier de données, fichiers temporaires | Conforme : utilisateur, administrateurs et système seulement ; écritures intermédiaires dans le dossier de données |
| Dépendances | `cargo deny`, `cargo audit`, dépendances inutilisées | Aucune faille ; trois crates non maintenues, indirectes ; deux dépendances inutilisées retirées |

Aucune revue par une personne extérieure au projet n'a encore été faite (SEC-011).
