# Sécurité — mesures implémentées

Ce document décrit les protections **réellement en place**. La politique de signalement des vulnérabilités est dans [../SECURITY.md](../SECURITY.md) ; les exigences prévues sont dans le README (section 18).

NEXORA est un seul processus natif : sans WebView ni IPC, il n'y a ni méthode exposée à du JavaScript, ni port réseau local. Les vues appellent directement les domaines, qui valident toutes leurs entrées.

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
- **Entrées** : noms de propriétaires et de dépôts validés avant d'entrer dans une URL ; URL de clonage limitées à https, ssh et `utilisateur@hôte:chemin` (chemins locaux, `file:` et `ext::` refusés) ; alias SSH résolus par `ssh -G` (aucune connexion), nom d'alias validé.
- **Liens et images** : les liens vers github.com s'ouvrent après une confirmation qui montre l'adresse.

### Opérations Git

Les chemins reçus de l'interface sont relatifs au dépôt (refus des chemins absolus et de `..`), passés après `--` ou par l'entrée standard avec `GIT_LITERAL_PATHSPECS=1`. Les noms de branches, de remotes et de références sont validés avant Git ; le message de commit passe par l'entrée standard. Les écritures d'un dépôt sont sérialisées. Les opérations destructrices (annulation des modifications, suppression d'une branche non fusionnée ou distante, push forcé, suppression d'un stash) demandent une confirmation qui en décrit les conséquences ; le push forcé n'existe qu'en `--force-with-lease` et exige de taper le nom de la branche. Les fichiers non suivis annulés vont à la corbeille ; une copie des fichiers suivis dont on annule les modifications est gardée dans `<données>/discarded/` (64 Mo au plus par annulation). La suppression d'une branche distante exige la saisie de son nom. Aucune demande d'identifiants dans un terminal invisible ; les identifiants écrits dans les URL sont masqués dans les messages et les logs. Les images d'un diff ne sont rendues qu'après reconnaissance de leur format (SVG exclu).

### Éditeurs et programmes détachés

L'ouverture d'un projet ou d'un chemin cliqué dans le terminal ne lance qu'un éditeur détecté à son emplacement d'installation, ou la commande personnalisée des paramètres (chemin absolu d'un `.exe`), sur le dossier d'un projet connu ou un fichier existant, avec des arguments séparés. Un programme qui doit survivre à NEXORA (un éditeur) démarre sans console, hors Job Object, et seulement s'il s'agit du chemin absolu d'un `.exe` existant.

### Git et identifiants

Aucune commande Git ne peut attendre des identifiants : `GIT_TERMINAL_PROMPT=0`, `GIT_ASKPASS=""`, `SSH_ASKPASS=""` et `SSH_ASKPASS_REQUIRE=never` (un `GIT_ASKPASS` hérité, comme celui que VS Code définit dans ses terminaux, faisait attendre Git 88 s). Les identifiants ne viennent que du gestionnaire d'identifiants configuré (Git Credential Manager).

## Chemins

`pathguard` (`nexora-core`) valide tout chemin reçu de l'extérieur : chemin absolu obligatoire, refus des octets NUL, des espaces de noms de périphériques Windows (`\\.\`, `\\?\`), des noms réservés (`CON`, `NUL`, `COM1`…), des flux de données alternatifs NTFS et des noms finissant par un espace ou un point. `Guard.Resolve` résout les liens symboliques et les jonctions avant de vérifier que la cible reste dans une racine autorisée. Un test de fuzzing (`FuzzPathGuard`) vérifie qu'aucune entrée acceptée ne sort de la racine.

## Secrets

- Stockés uniquement dans le coffre du système (`nexora-secrets`, Gestionnaire d'identifiants Windows) ; si le coffre est indisponible, l'opération échoue (`SECRET_STORE_UNAVAILABLE`) : jamais de repli en clair.
- *Paramètres › Confidentialité* supprime tous les secrets de l’application ; la réinitialisation aussi. La désinstallation ne touche pas au coffre : les supprimer avant.
- La base, les événements et les logs ne contiennent jamais de secret. Le type `Secret` ne s'affiche jamais (`***`).
- Tous les logs passent par le masquage, qui remplace les tokens GitHub, les en-têtes `Authorization`, les jetons `Bearer`, les clés privées et les identifiants dans les URL. Un test vérifie qu'aucun token d'un corpus d'exemples n'apparaît dans la sortie.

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

Assistant de commit : le seul contenu de dépôt envoyé hors de GitHub est le patch indexé, à la demande (bouton ✨), à l'API Gemini de Google avec la clé de l'utilisateur, en HTTPS et sans redirection. Les fichiers qui peuvent contenir des identifiants (`.env`, clés privées, certificats, jetons de gestionnaires de paquets) en sont retirés et le patch est coupé à 64 Kio ; ni le patch ni la réponse ne sont journalisés. Avec une clé gratuite, Google peut utiliser ce contenu pour améliorer ses produits : les paramètres le disent. La clé est dans le coffre du système, jamais en base, dans les logs (motifs masqués par `redact`) ni affichée de nouveau. Sans clé, rien n'est envoyé.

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
| Liens externes | Liens vers GitHub confirmés avant ouverture (`https` vers `github.com` seulement) ; liens du terminal `http` et `https` seulement, au clic | **Corrigé** : le bouton « Ouvrir sur GitHub » de la vue d'ensemble d'un projet ouvrait l'adresse sans confirmation |
| Arguments des profils | Découpage comme le runtime C et citation inverse | **Corrigé** : le découpage coupait aussi sur les espaces Unicode (U+0085, U+00A0…) ; seuls l'espace et la tabulation séparent désormais les arguments, comme sous Windows |

**Dépendances** : `cargo deny check` sans erreur (failles, licences, sources) ; `cargo audit` : aucune faille, trois crates signalées comme non maintenues, toutes indirectes : `bincode` 1 (par `syntect`), `paste` et `ttf-parser` (par GPUI). Aucune n'a de remplacement possible sans changer `syntect` ou GPUI ; elles sont suivies par l'audit hebdomadaire.

**Fuzzing** : tests de propriétés (`proptest`) nommés `fuzz_*` sur toutes les entrées venues de l'extérieur : sortie du terminal (liens et chemins), Markdown, adresses des remotes Git, configuration Git, adresses GitHub à ouvrir, lignes de commande des profils (découpage, et aller-retour citation puis découpage). Ils tournent à 256 cas dans les tests, et à 200 000 cas chaque nuit (`.github/workflows/fuzz.yml`). `cargo fuzz` n'est pas utilisé : il demande une chaîne nightly et son support de Windows est partiel.
