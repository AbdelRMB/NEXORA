# Intégration GitHub

La Phase 06 (MVP) ajoute la connexion du compte, l'inventaire GitHub de tous les dépôts de l'ordinateur, une synchronisation honnête et la section GitHub façon GitHub Desktop. La Bêta ajoute les Pull Requests, les issues, GitHub Actions, les releases, le code distant et l’administration des dépôts.

## Identification des dépôts

Aucun scan supplémentaire : chaque dépôt trouvé par la découverte est classé d'après ses remotes.

| Niveau | Sens |
|---|---|
| 1 | Aucun remote GitHub (compté sur la page GitHub, non listé) |
| 2 | Remote GitHub, pas encore vérifié (pas de compte connecté, ou pas encore lu) |
| 3 | Vérifié : accessible avec le compte connecté |
| 4 | Indisponible, avec la raison : introuvable (supprimé, ou privé sans accès), accès refusé, restriction de l'organisation, injoignable, archivé |

- **Remote principal** : `origin`, sinon le remote de l'upstream de la branche courante, sinon le premier remote GitHub.
- **Alias SSH** (`git@github-work:owner/repo`) : ils sont résolus avec `ssh -G <alias>`, qui lit la configuration SSH sans se connecter. Le résultat est gardé 24 h (`github_ssh_aliases`).
- **Dépôt renommé ou transféré** : GitHub redirige, et le nouveau nom est enregistré. Les détails du dépôt proposent alors de mettre à jour l'URL du remote (`git remote set-url`), après confirmation.
- **Clones multiples** : le nombre de clones d'un même dépôt est affiché, et un filtre les regroupe.

## Client API

Le client est écrit dans le projet (`nexora-github`, [ADR-0008](./adr/0008-client-github-maison.md)) et utilise `ureq` avec `native-tls` (SChannel, certificats du système). Chaque requête envoie `User-Agent: Nexora/<version>`, `Accept: application/vnd.github+json` et `X-GitHub-Api-Version: 2022-11-28`.

- **Cache persistant** (`github_api_cache`) : la clé combine compte, méthode et URL, et l'entrée garde l'ETag. Une copie fraîche est servie sans requête ; au-delà, une requête conditionnelle `If-None-Match` est envoyée, et une réponse 304 reprend la copie sans consommer de quota.
  - Durées de fraîcheur : dépôt 1 h, branche 2 min, listes 5 min, profil 6 h.
  - Purge quotidienne des entrées expirées depuis 30 jours.
- **File à priorités** : action de l'utilisateur, vue affichée, page globale, puis fond. 4 requêtes au plus en même temps ; les lectures identiques en cours sont partagées ; les écritures passent une à une.
- **Vue ouverte** : relue chaque minute (requête conditionnelle, gratuite si rien n’a changé), seulement tant qu’elle est à l’écran et que la fenêtre est active.
- **Pull requests suivies** : celles ouvertes par le compte, assignées ou à relire (30 de chaque) sont lues toutes les 5 minutes en une requête GraphQL. Une revue, un commentaire d’une autre personne ou la fin des checks donne une notification ; rien n’est annoncé à la première lecture.
- **Page globale** : la description et la branche suivie de 20 dépôts sont lues en une requête GraphQL ; ceux que GitHub ne donne pas sont relus un par un en REST, ce qui en dit la raison.
- **Limites** :
  - en-têtes `X-RateLimit-*` lus ;
  - sous 10 % du quota, les requêtes de la page globale et de fond attendent le renouvellement ;
  - limite secondaire (403 ou 429, `Retry-After`) : pause obligatoire ;
  - événement `github.rateLimited` ; quota affiché dans *Settings › GitHub* et dans la barre d'état.
- **Erreurs** :

  | Cause | Code |
  |---|---|
  | Réseau | `GITHUB_OFFLINE` (3 essais, backoff exponentiel avec gigue) |
  | 401 | Vérifié par `GET /user`, jusqu'à 3 fois. Jeton encore accepté : `GITHUB_UNAVAILABLE`, le compte reste connecté. Refusé : `GITHUB_AUTH_EXPIRED`, le compte passe à « expiré » ; NEXORA réessaie seul avec le jeton du coffre après 15 min, puis toutes les 6 h |
  | 403 | `GITHUB_FORBIDDEN`, `GITHUB_ORG_RESTRICTED` (organisation qui restreint les OAuth Apps) |
  | 404 | `GITHUB_NOT_FOUND` |
  | 409, 422 | `GITHUB_VALIDATION`, avec le message de GitHub |
  | 5xx | `GITHUB_UNAVAILABLE`, après plusieurs essais |

  Quand GitHub est injoignable, la copie en cache est rendue.
- **Hors ligne** : après 3 échecs réseau consécutifs, un bandeau s'affiche et les rafraîchissements de fond sont suspendus. Une sonde (`GET /rate_limit`, gratuite) relance la connexion chaque minute (`github.connectionChanged`).

## Serveur

NEXORA travaille avec un seul serveur à la fois : github.com, un GitHub Enterprise Server ou une entreprise sur `*.ghe.com`. Il est choisi dans *Paramètres › GitHub* et lu une fois au démarrage (`nexora_core::github_host`).

| Serveur | API REST | GraphQL |
|---|---|---|
| github.com | `https://api.github.com` | `https://api.github.com/graphql` |
| `<nom>.ghe.com` | `https://api.<nom>.ghe.com` | `https://api.<nom>.ghe.com/graphql` |
| GitHub Enterprise Server | `https://<serveur>/api/v3` | `https://<serveur>/api/graphql` |

Se connecter à un serveur d'entreprise demande le client ID d'une OAuth App créée sur ce serveur, avec le Device Flow activé.

Les dépôts de github.com restent dans les projets quand un autre serveur est choisi, sans leurs pages GitHub. Vérifié avec des tests automatiques, jamais avec un vrai serveur d'entreprise : une fonction que sa version ne connaît pas répond par une erreur.

## Authentification

Voir [ADR-0009](./adr/0009-authentification-github.md).

La connexion se fait **uniquement par le navigateur** : aucun jeton ni mot de passe n'est saisi dans NEXORA.

- **Device Flow** (OAuth App, identifiant client injecté à la construction par `NEXORA_GITHUB_CLIENT_ID`) :
  - le code est affiché en grand, avec un bouton « Copier le code et ouvrir GitHub » et un compte à rebours ;
  - l'attente respecte `interval` et `slow_down`, et gère `authorization_pending`, `expired_token`, `access_denied` ainsi que l'annulation.
  - Une version compilée sans identifiant client indique qu'elle ne peut pas se connecter ; `cargo xtask release` refuse de construire une version publiée sans lui.
- **Comptes connectés par jeton** (versions précédentes) : ils restent connectés, avec le lien vers les jetons de GitHub dans *Settings › GitHub* ; un nouveau compte ne peut plus être connecté ainsi.
- **Scopes** : `repo`, `read:org` et `user:email` à la connexion ; les autres sont accordés depuis *Settings › GitHub* par un nouveau Device Flow.
- **Stockage** :
  - le jeton est gardé uniquement dans le coffre système (`github:<id>`) ;
  - `github_accounts` garde le login, le nom, l'avatar, les scopes et la méthode, jamais le jeton ;
  - le jeton n'est injecté que dans l'en-tête `Authorization`, par le client. Des tests vérifient qu'il n'apparaît ni en base ni dans les événements.
- **Compte** : relu au démarrage (après 1 min) puis toutes les 6 h. L'avatar et le login s'affichent dans la barre d'état et dans *Settings › GitHub*.
- **Plusieurs comptes** (*Settings › GitHub*, « Ajouter un compte ») : un compte principal, utilisé partout où aucun autre n’est choisi (notifications, gists, étoiles, Projects, profil, clonage).
  - Un dépôt est lu et modifié avec, dans l’ordre : le compte choisi pour lui (*Dépôt › Paramètres du dépôt*), celui choisi pour son propriétaire (*Settings › GitHub*), le compte qui porte le nom du propriétaire, le compte principal (`github_account_rules`).
  - Une requête GraphQL qui ne nomme qu’un identifiant part avec le compte qui a lu cet identifiant.
  - Chaque compte a son jeton dans le coffre, son cache et son quota. Les nouvelles des pull requests suivies viennent de tous les comptes.
  - Git garde ses propres identifiants (Git Credential Manager) pour push, pull et fetch.
- **Déconnexion** : elle supprime le jeton, le compte et ce qu’il a lu (le compte suivant devient principal), puis propose la page de révocation de github.com.

## Synchronisation

L'état combine :

- la vue **locale** : avance et retard sur la branche de suivi, date du dernier fetch (`FETCH_HEAD`) ;
- la vue **vérifiée** : commit de la branche sur GitHub comparé au commit de la branche de suivi locale, puis `GET /compare` pour compter les nouveaux commits.

| État | Sens |
|---|---|
| `SYNCED` | Vérifié depuis moins d'une heure, identique |
| `AHEAD`, `BEHIND`, `DIVERGED` | D'après les références locales, ou vérifié |
| `REMOTE_CHANGED_SINCE_FETCH` | GitHub a de nouveaux commits depuis le dernier fetch |
| `NO_UPSTREAM`, `DETACHED` | Pas de branche de suivi, HEAD détaché |
| `UNKNOWN` | Non vérifié |

Un dépôt n'est jamais « synchronisé » sans upstream et sans vérification récente. La source (« vérifié sur GitHub » ou « d'après le dernier fetch ») et la date sont affichées.

Le rafraîchissement est manuel (« Rafraîchir », « Tout rafraîchir ») ou périodique (`github.syncInterval` : jamais, 15 min, 1 h par défaut, 6 h). Il ne lance **jamais** `git fetch`. Un changement de remotes (`git.remotesChanged`) reclasse le dépôt.

## Section GitHub (`/github`)

- **Dépôts** : tableau de tous les dépôts liés à GitHub, quel que soit le disque.
  - Colonnes : nom et description, emplacement, branche locale et upstream, synchronisation avec source et date, avance et retard, dernier commit local, visibilité, accès.
  - Filtres : tous, synchronisés, en avance, en retard, divergents, modifications locales, privés, publics, indisponibles, plusieurs clones, archivés, forks.
  - Regroupements par propriétaire ou par disque.
  - Une ligne s'ouvre dans *Dépôt courant*.
  - Actions : l'ouvrir dans la section, ouvrir le projet, l'afficher sur GitHub, fetch, pull, push, rafraîchir ; fetch groupé de la sélection.
  - Hors connexion, un bandeau invite à se connecter.
- **Dépôt courant** (GitHub Desktop), affiché en premier sur le dernier dépôt ouvert : sélecteur de dépôt (aussi ceux qui ne sont pas sur GitHub), menus *Dépôt* et *Branche*, sélecteur de branche, et un bouton unique selon l'état (*Publish branch*, *Pull n*, *Push n*, *Fetch origin*). En dessous, la vue Git (Phase 05) et ses ajouts :
  - **Changes** : co-auteurs choisis parmi les collaborateurs (trailer reconnu par GitHub) ; annulation du dernier commit non poussé (`GIT_COMMIT_PUSHED` sinon) ; avertissement si l'e-mail de l'identité Git n'est pas lié au compte, avec l'adresse `noreply` proposée.
  - **Conflits** : assistant bloc par bloc (ma version, l'origine, la leur, résultat modifiable), garder un fichier entier, ouvrir dans l'onglet *Éditeur*, continuer ou abandonner le merge, le rebase, le cherry-pick ou le revert (abandon confirmé), passer un commit pendant un rebase (confirmé).
  - **Fichiers** : ouvrir dans l'onglet *Éditeur*, afficher dans l'Explorateur (fichier sélectionné, ou son dossier s'il a été supprimé), copier le chemin complet ou relatif, voir le fichier sur GitHub (branche courante, adresse échappée et confirmée avant ouverture), ignorer un fichier ou une extension (`.gitignore`). Annuler des modifications en garde une copie dans `<données>/discarded/`.
  - **History** : copier le hash, reset ou checkout sur un commit, le monter ou le descendre, squash dans le précédent, modifier son message, le retirer, cherry-pick, revert, nouvelle branche ou tag depuis un commit, voir le commit sur GitHub.
  - **Tags** (menu *Branche › Tags…*) : liste des tags locaux, du plus récent au plus ancien (annotés signalés), filtre par nom ou message, tags absents du remote marqués « non poussé » (`git ls-remote --tags --refs`, rien n'est marqué hors ligne) ; nouveau tag sur le commit courant (léger, ou annoté avec un message), pousser un tag ou tous (`git push <remote> --tags`), supprimer après confirmation, aussi sur le remote si demandé.
  - **Paramètres du dépôt** (menu *Dépôt*) : URL du remote (`origin`, sinon le premier ; affichée sans mot de passe ni jeton, adresse HTTPS ou SSH vérifiée) et fichiers ignorés (`.gitignore` à la racine, 1 Mo au plus ; vide, il est supprimé). Seul ce qui a changé est écrit.
  - **Pull requests** : relecteurs, assignés, labels et jalon (bouton *Relecteurs, labels…* sous l'en-tête ; listes des collaborateurs, labels et jalons ouverts du dépôt ; labels, assignés et jalon en un `PATCH` de l'issue, relecteurs ajoutés ou retirés par `requested_reviewers` ; sans accès en écriture, la liste des personnes se limite à celles déjà choisies) ; modifier le titre, la description et la branche de base (seuls les champs changés sont envoyés) ; passer de brouillon à prête pour relecture et l'inverse (API GraphQL, `node_id` de la PR), après confirmation ; commenter, fermer, rouvrir et fusionner (commit de fusion, squash ou rebase ; refusé si la branche a bougé depuis l'affichage), après confirmation ; checkout de la branche d'une PR, y compris depuis un fork (remote ajouté, branche locale `pr/<numéro>` qui suit la sienne), pour y pousser des commits.
  - **Issues** : liste (les pull requests, que l'API mêle aux issues, sont retirées) filtrée par état, les miennes, assignées, label et texte (titre, auteur ou numéro) ; détail avec la description, les commentaires et les événements dans l'ordre (labels, assignés, jalon, titre, fermeture, réouverture, verrouillage) ; commenter ; modifier le titre et la description (seuls les champs changés sont envoyés) ; assignés, labels et jalon ; fermer comme terminée ou non planifiée et rouvrir, après confirmation. Nouvelle issue (bouton de l'onglet ou menu *Dépôt*) : modèles Markdown de `.github/ISSUE_TEMPLATE` (titre, labels et assignés de l'en-tête compris) ou `ISSUE_TEMPLATE.md`, aperçu, puis résumé à confirmer. Les formulaires d'issue YAML ne sont pas lus. Un dépôt où les issues sont désactivées (réponse `410`) l'indique.
  - **Actions** : les 100 dernières exécutions, filtrées par statut (toutes, en cours, échouées), workflow et branche ; détail avec l'état et la durée des jobs et de leurs étapes ; log d'un job terminé, avec ses couleurs, une recherche et la copie (32 Mo au plus, non gardé sur le disque ; un log supprimé par GitHub l'indique) ; relancer tous les jobs ou ceux en échec, ou annuler une exécution en cours, après confirmation. Le bouton *Lancer un workflow* choisit le workflow, la branche et les entrées déclarées par `workflow_dispatch` (écrites en blocs YAML ; un nom d'environnement se saisit en texte), et permet d'activer ou de désactiver un workflow. Les exécutions en cours sont relues toutes les 30 s tant que la vue est affichée. Les artefacts d’une exécution sont listés sous ses jobs, à télécharger (ZIP, 500 Mio au plus) ou à supprimer après confirmation. Le bouton *Fichiers de workflow* ouvre dans l’éditeur ceux du dépôt local ou en crée un ; les erreurs certaines sont signalées pendant la frappe. Après un push fait dans NEXORA, une notification annonce la fin de chaque workflow lancé, même si la vue est fermée.
  - **Branches** :
    - merge, squash and merge, rebase de la branche courante avec aperçu, comparaison (commits présents d’un seul côté, au choix, `A..B` et `B..A` ; fichiers modifiés et lignes ajoutées ou retirées depuis la séparation, `diff --numstat A...B` ; différence globale) ;
    - suppression d'une branche distante après saisie de son nom ;
    - changement de branche avec des modifications : « Les laisser sur la branche » (stash rattaché, proposé au retour) ou « Les emporter ».
- **Code** (onglet de *Dépôt courant*) : le dépôt tel qu'il est sur GitHub, sans clone ni fetch.
  - Branche ou tag au choix, ou commit de l'historique ; arborescence lue en une requête (`git/trees?recursive=1`, un avertissement signale une liste tronquée par GitHub) ; recherche d'un fichier par son nom ou son chemin.
  - Fichier : code coloré (2 Mio au plus), Markdown sans HTML, images (20 Mio au plus) ; *blame* (GraphQL) ; historique (100 commits) ; copie ; téléchargement (100 Mio au plus) vers un emplacement choisi. Le contenu n'est pas gardé en cache.
  - Accueil : description, topics, étoiles, forks, abonnés, licence, langages, dernières releases, contributeurs et README.
- **Étoiles** : dépôts étoilés (1 000 au plus), filtrés par nom, description, langage ou liste d’étoiles ; les classer dans une liste, les cloner, les ouvrir sur GitHub ou retirer l’étoile. L’accueil du code permet de donner une étoile et de choisir le niveau de notification.
- **Notifications** : boîte de réception filtrée par dépôt, raison et non lues ; marquer lue ou terminée, se désabonner, tout marquer comme lu (confirmé). Une PR, une issue, un run ou une release s'ouvre dans NEXORA si le dépôt est sur cet ordinateur, sinon sur GitHub après confirmation ; une discussion ouvre l’onglet *Discussions* du dépôt.
- **Cloner** : depuis les dépôts du compte et des organisations (recherche), ou depuis une URL HTTPS ou SSH. Le dossier proposé est le **dossier des dépôts** (`C:\Nexora\Github` par défaut, créé au premier clone, modifiable dans Paramètres › GitHub) ; un autre dossier peut être choisi. Le dépôt rejoint *Projects*. « Nouveau dépôt » propose le même dossier.
- **Déplacer dans le dossier des dépôts…** : au clic droit sur un dépôt qui n'y est pas ([détails](./DISCOVERY.md#déplacement-dans-le-dossier-des-dépôts)).
- **Nouveau dépôt** :
  - nom, description, README, `.gitignore` et licence tirés des modèles de GitHub ;
  - premier commit ;
  - publication possible sur le compte ou une organisation, en public ou en privé ;
  - ou création directement sur GitHub (*Sur GitHub*), avec ces fichiers ou depuis un dépôt modèle, puis clonage si demandé. Si le clonage échoue, le dépôt créé reste sur GitHub et l'erreur est affichée.

## Détails d'un dépôt

Ouverts par le menu *Dépôt › Détails du dépôt* de l'onglet Dépôt courant, ils affichent le dépôt, la visibilité, l'accès, la description, le remote, la synchronisation, la branche par défaut, le dépôt parent, les étoiles et les clones. Ils offrent ces actions :

- afficher sur GitHub, rafraîchir ;
- **Publier** un dépôt absent de GitHub ;
- **Fork** d'un dépôt sans droit d'écriture : le fork devient `origin` et l'original devient `upstream`, après confirmation ;
- **Synchroniser le fork** (`merge-upstream`) ;
- mettre à jour le remote d'un dépôt renommé.

## Administration d’un dépôt

Le menu *Dépôt › Administrer sur GitHub…* lit les réglages du dépôt courant. Un compte qui n’est pas administrateur les voit sans pouvoir les changer.

- **Général** : nom, description, site, topics, visibilité, branche par défaut, fonctionnalités et options de fusion. Seuls les champs changés sont envoyés. Un renommage, un changement de visibilité ou de branche par défaut affiche ses conséquences avant d’enregistrer ; après un renommage, le remote de chaque dossier de l’ordinateur est mis à jour.
- **Accès** : personnes ayant un accès direct, invitations en attente et équipes (dépôt d’une organisation), avec leur rôle. Inviter, changer un rôle, retirer un accès ou annuler une invitation (confirmé). Le propriétaire n’est pas modifiable.
- **Branches** : rulesets du dépôt et de l’organisation (ces derniers en lecture seule) et protection classique (affichée, peut être retirée). Le formulaire d’un ruleset couvre la branche par défaut, toutes les branches ou des noms avec `*`. Ce que NEXORA n’affiche pas dans un ruleset existant est conservé.
- **Intégrations** (administrateurs seulement) : webhooks, clés de déploiement et GitHub Pages. Le secret d’un webhook est envoyé à GitHub et n’est ni gardé ni relu ; laisser le champ vide garde le secret en place. Une clé privée collée par erreur est refusée avant tout envoi.
- **Actions** : secrets et variables du dépôt, d’un environnement ou de l’organisation, environnements et caches. Un secret est chiffré sur l’ordinateur avec la clé publique donnée par GitHub, puis envoyé ; il n’est ni gardé ni relu. Un nouveau secret d’organisation n’est donné qu’à ce dépôt ; en remplacer un ne change pas qui l’utilise. Les secrets d’une organisation demandent le scope `admin:org`.
- **Zone dangereuse** : archiver ou désarchiver, transférer (saisie de `owner/nom`), supprimer (saisie de `owner/nom`, permission `delete_repo` à ajouter dans Paramètres › GitHub). Les dossiers de l’ordinateur liés au dépôt supprimé sont listés et ne sont pas touchés.

## Règles

- Toute écriture sur GitHub affiche ce qui va changer et demande une confirmation.
- Les contenus venant de GitHub (descriptions, noms, messages) sont affichés comme du texte.
- Un lien vers github.com ne s'ouvre qu'après une confirmation qui montre l'adresse (https et domaines GitHub uniquement).
- Aucune image distante n’est chargée : les avatars ne sont pas affichés.

## Indicateur GitHub Actions

La liste des projets et la page des dépôts montrent une icône pour le dernier commit de la branche courante qui a des exécutions, tous workflows réunis : un échec l'emporte, puis ce qui est encore en cours. Les exécutions venues d'un fork ne comptent pas. L'état est lu pendant la vérification des dépôts (un appel de plus par dépôt), à l'ouverture de l'onglet Actions et pendant le suivi d'un push ; il est gardé dans `github_ci` et effacé à la déconnexion.

## Ce qui reste à faire

- **Parité GitHub Desktop** : réordonner ou fusionner des commits par glisser-déposer (le menu d’un commit le fait déjà), créer une branche depuis une PR.
- **Page globale** : colonne du dernier commit distant, liste des dépôts sans remote GitHub (comptés seulement), vue de comparaison des clones.
- **Autres** : taille maximale configurable du cache ; demande automatique d'un scope au premier usage d'une fonctionnalité.

## Faisable sans le site

Liste tenue à jour à chaque livraison : *Fait*, *Pas encore* ou *Impossible par l’API*.

| Action | État |
|---|---|
| Se connecter, se déconnecter, voir le quota | Fait |
| Lister, filtrer et rafraîchir ses dépôts locaux liés à GitHub | Fait |
| Cloner, créer, publier, forker, synchroniser un fork | Fait |
| Commit, push, pull, fetch, branches, merge, rebase, stash, conflits | Fait (Phase 05 et 06) |
| Pull Requests et issues : lire, créer, commenter, modifier, trier, fermer, rouvrir, fusionner une PR | Fait |
| Actions : lire les exécutions, les jobs et les logs, relancer, annuler, lancer, activer ou désactiver un workflow | Fait |
| Releases, notifications, code distant, création d'un dépôt | Fait |
| Gists : lire, créer, modifier, étoiler, cloner, supprimer | Fait |
| Profil, statut, adresses e-mail, clés SSH et GPG | Fait |
| Chercher sur GitHub, consulter, étoiler, forker et cloner un dépôt quelconque, voir un profil | Fait |
| Organisations : membres, équipes, dépôts, invitations | Fait |
| Projects (v2) : tableaux, listes, champs, déplacement et ajout de cartes | Fait |
| Discussions : catégories, lecture, création, réponses, réponse retenue | Fait |
| Alertes de sécurité, avis, statistiques et paquets d’un dépôt | Fait |
| Administrer un dépôt : réglages, accès, rulesets, webhooks, clés, Pages, transfert, suppression | Fait |
| Secrets, variables, environnements, caches et artefacts d’Actions ; écrire un workflow | Fait |
| Étoiles et listes d’étoiles, abonnement à un dépôt | Fait |
| Vues mises à jour en direct, nouvelles des pull requests suivies | Fait |
| Créer un projet (Projects), modifier ses champs ou ses vues | Pas encore |
| Afficher les avatars et les images distantes des textes | Pas encore (aucune image distante n’est chargée) |
| Wiki : lire et modifier | Pas encore dans une vue dédiée (dépôt Git clonable) |
| Codespaces, Copilot, Marketplace, Sponsors | Pas encore (non prévu) |
| Facturation, sécurité du compte (2FA, mot de passe, sessions), création d’une organisation | Impossible par l'API : lien vers github.com |

## Implémentation (`nexora-github`)

- Client écrit dans le projet ([ADR-0008](./adr/0008-client-github-maison.md)) et authentification ([ADR-0009](./adr/0009-authentification-github.md)).
- Cache ETag, tables `github_*` et jeton dans le coffre (`NEXORA:github:*`) : la connexion est conservée d'une version à l'autre.
- L'identifiant de l'application OAuth est injecté au build (`option_env!("NEXORA_GITHUB_CLIENT_ID")`) ; sans lui, seule la connexion par jeton est proposée.
