# Git

Le module Git (Phase 05) : l'état des dépôts, la vue Git d'un projet et les opérations quotidiennes, sans terminal externe. NEXORA exécute uniquement le Git installé sur l'ordinateur ([ADR-0007](./adr/0007-git-cli-uniquement.md)) : hooks, signature, Git Credential Manager et configuration de l'utilisateur sont respectés.

## Exécution sûre

Toutes les commandes passent par `nexora-git` (module `exec`), puis par `nexora-process` :

- arguments séparés, jamais de shell ; `-C <dossier>` validé par `pathguard` ;
- chemins des fichiers après `--`, ou par l'entrée standard (`--pathspec-from-file=- --pathspec-file-nul`) pour les listes longues, avec `GIT_LITERAL_PATHSPECS=1` : `*`, `[ab]` ou `:(exclude)` restent des noms de fichiers ;
- noms de branches et de références validés (`ValidateRef`, règles de `git check-ref-format`, refus d'un `-` initial) ; messages de commit transmis par l'entrée standard (`git commit -F -`) ;
- aucune demande d'identifiants dans un terminal invisible : `GIT_TERMINAL_PROMPT=0`, `GIT_ASKPASS` et `SSH_ASKPASS` vides. Les opérations réseau laissent le Git Credential Manager afficher sa propre fenêtre (`GCM_INTERACTIVE=auto`) ;
- lectures sans verrou (`--no-optional-locks`) ; écritures sérialisées par dépôt ; un `index.lock` laissé par un autre programme donne `GIT_LOCKED` avant même de lancer Git ;
- identifiants des URL masqués (`https://***@hôte`) dans les messages, la progression et les logs.

Les échecs sont convertis en codes : `GIT_DIRTY`, `GIT_NOTHING_TO_COMMIT`, `GIT_IDENTITY_MISSING`, `GIT_NO_UPSTREAM`, `GIT_DIVERGED`, `GIT_NON_FAST_FORWARD`, `GIT_AUTH_REQUIRED`, `GIT_NETWORK`, `GIT_REMOTE_NOT_FOUND` (dépôt distant supprimé, renommé ou caché à ce compte), `GIT_CONFLICT`, `GIT_BRANCH_NOT_MERGED`, `GIT_BRANCH_EXISTS`… Les autres échecs donnent `GIT_FAILED`, avec la sortie de Git et des hooks (paramètre `output`).

## Statuts en arrière-plan

Une file à priorités lit le statut des dépôts, 4 à la fois. L'ordre des priorités : projet affiché, puis projets visibles à l'écran, puis favoris et dépôts surveillés, puis le reste.

- Une demande déjà en attente n'est pas dupliquée. Un dépôt redemandé pendant sa lecture est relu ensuite.
- Au démarrage, tous les dépôts sont mis en file, la lecture étalée dans le temps (150 ms de pause entre deux dépôts de priorité basse).
- Les changements sont annoncés par lots (`git.statusChanged`).

Le dépôt affiché est surveillé (dossier de travail et dossier Git) : ce qu'un terminal ou un autre programme y fait (stage, commit, push, changement de branche) met la vue à jour sans la quitter.

Le dernier commit est relu seulement quand HEAD a bougé et enregistré avec le statut (migration 00009). Les remotes vus par Git (`insteadOf` appliqué) sont synchronisés à l'ouverture de la vue et après chaque fetch (`git.remotesChanged`).

## Vue Git d'un projet

Onglet *Git* de la vue projet :

| Zone | Contenu |
|---|---|
| En-tête | Branche (ouvre le sélecteur), upstream, avance et retard, date du dernier fetch, dernier commit (auteur, date relative), boutons Fetch, Pull, Push ou Publish |
| Bannières | Opération en cours (merge, rebase, cherry-pick, revert, bisect), gros dépôt (50 000 fichiers suivis ou 2 Go d'objets), liste tronquée |
| *Changes* | Sections Conflits, Indexés, Modifications, Non suivis avec compteurs ; liste ou arborescence ; renommages `ancien → nouveau` ; filtre ; sélection multiple (Ctrl, Maj) ; `Espace` (stage ou unstage), `Suppr` (annuler, confirmé) ; glisser vers « Indexés » ; menu contextuel (historique du fichier) |
| Stage partiel | Lignes choisies dans le diff (clic, Maj+clic pour une plage) ou bloc entier : stage, unstage, annulation confirmée (copie du fichier gardée). Le patch de git est réduit aux lignes choisies et appliqué par `git apply` ; rien n’est fait si le fichier a changé depuis son affichage |
| Diff | Unifié ou côte à côte, coloration syntaxique selon l'extension, numéros de ligne, option « ignorer les espaces », renommages et changements de mode affichés, aperçu avant et après des images, diff de plus de 1 Mo chargé à la demande |
| Commit | Titre (compteur 50/72), description, auteur effectif, case *amend*, bouton « Commit sur `<branche>` », `Ctrl+Entrée`, brouillon gardé par projet (`nexora.git.drafts`), bouton ✨ qui fait rédiger le titre et la description par Gemini avec la clé de l'utilisateur (Paramètres › Git ; patch indexé sans les fichiers sensibles ; en cas d'échec, le formulaire ne change pas et un message dit pourquoi) |
| *History* | Historique paginé (500 commits par page, liste virtualisée), branche courante, toutes ou celles qu'on choisit, ligne principale seule, recherche (message, auteur, hash), historique d'un fichier (`--follow`), détail d'un commit (fichiers et diff), graphe des branches |
| *Branches* | Récentes, locales, distantes ; checkout, création (depuis HEAD, une branche), renommage, suppression locale ou distante |
| *Stashes* | Stash (message, non suivis, seulement l'index), liste, contenu, apply, pop, drop |

## Opérations

| Opération | Détail |
|---|---|
| Stage, unstage | `git add -A` ; `git restore --staged` (ou `git rm --cached` sans commit) |
| Annuler | `git restore --worktree` pour les fichiers suivis ; fichiers non suivis mis à la corbeille. La confirmation liste les fichiers et précise que les modifications des fichiers suivis sont perdues |
| Commit | Hooks exécutés, sortie affichée en cas d'échec ; signature selon la configuration de l'utilisateur ; événement `git.commitCreated`, activité du projet |
| Avertissements | Identité absente (dialogue pour la définir, dépôt ou global) ; branche protégée (`git.protectedBranches`, `main, master` par défaut) ; fichier indexé probablement secret (`.env`, `.pem`, `.key`, `id_rsa`…) ou de plus de 5 Mo : confirmation |
| Fetch | `git fetch --prune` d'un remote ou de tous, progression dans une tâche annulable. Fetch automatique optionnel (`git.autoFetch`, toutes les 15 min par défaut, 5 min au moins) des dépôts favoris et ouverts |
| Pull | Stratégie `git.pullStrategy` : `ff-only` (défaut), `rebase` ou `merge`. Modifications locales : stash automatique proposé (`--autostash`). Branches divergentes : `GIT_DIVERGED` |
| Push | Branche courante. Premier push : confirmation de publication (`--set-upstream`). Refus *non fast-forward* : explication, puis « Pull, puis push ». Push forcé uniquement en `--force-with-lease`, dans le menu, après avoir tapé le nom de la branche. Option « avec les tags » (`--follow-tags`) |
| Branches | `git switch` ; une branche distante crée une branche de suivi. Si des modifications gênent : stash puis bascule. Suppression avec `-d` ; si des commits n'existent nulle part ailleurs, leur nombre est affiché et une confirmation « danger » est demandée. Suppression distante confirmée à part |
| Sélecteur | `Ctrl+Maj+B` : recherche floue dans les branches du projet affiché, création d'une branche du nom tapé |

Les opérations écrivent dans le dépôt, puis publient `git.operationCompleted` (projet, opération, succès ou code d'erreur) et relisent le statut.

## Tous les dépôts

*Projects › Git repositories* (`/projects/git`, commande « Show every Git repository ») : un tableau de tous les dépôts. Colonnes : nom, branche, modifications, avance et retard, dernier commit.

- Filtres combinables : modifiés, non poussés, en retard, conflits, HEAD détaché.
- Recherche, sélection multiple et « Fetch » de la sélection (tâche `git.fetchMany`, 4 dépôts à la fois).
- Les 200 premières lignes affichées sont lues en priorité.

## Graphe des branches

L'historique montre à gauche des commits une colonne par ligne de développement : un point par commit, un anneau pour un commit de merge, et une ligne vers chaque parent. Une ligne garde sa colonne et sa couleur jusqu'à sa fin ; rien ne bouge quand la page suivante est chargée.

- Les commits sont lus avec `--date-order` : un commit n'apparaît jamais avant ses enfants.
- 10 colonnes au plus dans la vue d'un projet, 6 dans la section GitHub, plus étroite : au-delà, les lignes partagent la dernière colonne. Dans la section GitHub, le hash laisse sa place à l'auteur à partir de 3 colonnes ; il reste affiché dans le détail du commit.
- *Choisir…* lit jusqu'à 50 branches, locales ou distantes, dans un même graphe. Un choix vaut tant que l'onglet est ouvert.
- *Ligne principale seulement* (`--first-parent`) garde les merges sans les commits qu'ils apportent.
- Le commit choisi met en avant les lignes de ses ancêtres et de ses descendants parmi les commits chargés ; les autres s'estompent.
- Pas de graphe pour une recherche ou l'historique d'un fichier, dont les commits ne se suivent pas.
- *Toutes les branches* laisse de côté les commits internes des stashes.

## Blame d'un fichier

`Git::blame` lance `git blame --porcelain -- <chemin>` sur le fichier du disque et rend une suite de plages (`BlameRange` : première ligne, nombre de lignes, commit, sujet, auteur, date). Les lignes pas encore commitées ont un hash vide. L'aperçu d'un fichier de l'onglet *Files* affiche ces plages à gauche du texte, en lecture seule ; un clic ouvre le commit dans l'historique. Le même affichage (`views/blame.rs`) sert au code lu sur GitHub.

## Limites actuelles

Le blame d'un fichier ne suit pas les lignes déplacées d'un fichier à l'autre (`-C`).

## Merge

Le menu d'une branche (*Merger … dans …*, *Squash and merge…*) ou *Branche › Merger dans la branche courante…* ouvre le dialogue de merge. La branche se choisit dans le dialogue ; avant tout changement, il montre les commits qui arrivent, les fichiers modifiés et, avec Git 2.38 ou plus récent, ceux qui seront en conflit (`git merge-tree`, qui ne touche ni l'index ni l'arbre de travail). On choisit un commit de merge (avec `--no-ff` pour en créer un même quand une avance rapide suffirait) ou un squash, qui indexe les changements et laisse écrire le commit. En cas de conflit, l'assistant de conflits prend le relais ; *Abandonner*, dans la bannière, annule le merge.

## Rebase

Le menu d'une branche (*Rebaser … sur …*) ou *Branche › Rebaser la branche courante…* ouvre le dialogue de rebase. Avant tout changement, il montre :

- les commits rejoués (sans les commits de merge, ni les changements que l'autre branche contient déjà) et les nouveaux commits de la branche choisie ;
- avec Git 2.40 ou plus récent et 50 commits au plus, le premier commit qui sera en conflit et ses fichiers. Les commits sont essayés l'un après l'autre avec `git merge-tree` : seuls des objets qu'aucune branche ne référence sont écrits. Ce qui suit un conflit dépend de sa résolution et n'est pas prévu ;
- si des commits déjà poussés sont réécrits (le prochain push devra être forcé), si des commits de merge ne sont pas gardés, et si des modifications non commitées seront mises de côté (`--autostash`) puis remises en place.

Quand le rebase s'arrête sur un conflit, la bannière propose *Continuer*, *Passer ce commit* (`--skip`, confirmé : le commit et ses modifications sont retirés de la branche) et *Abandonner*.

## Reset

*Reset sur ce commit…*, dans le menu d'un commit de l'historique, ramène la branche courante sur ce commit. Le dialogue montre les commits retirés, ceux qui sont déjà poussés (le prochain push devra être forcé) et les fichiers concernés, puis propose :

| Mode | Modifications des commits retirés | Modifications non commitées |
|---|---|---|
| Soft | gardées, indexées | gardées |
| Mixed (défaut) | gardées, non indexées | gardées, non indexées |
| Hard (bouton rouge) | annulées | annulées, avec une copie des fichiers dans `<données>/discarded` |

Les fichiers non suivis ne sont pas touchés. Un commit hors de la branche courante est refusé.

## Conflits

En cas de conflit, la bannière l'indique et les fichiers apparaissent dans la section Conflits. Choisir un fichier ouvre l'assistant : pour chaque conflit, ma version, la version d'origine et la leur ; on prend l'une, l'autre ou les deux, ou on écrit le résultat, puis *Marquer comme résolu* écrit le fichier et l'ajoute à l'index. On peut aussi garder tout un fichier d'un côté, ou l'ouvrir dans l'éditeur. *Continuer* ou *Abandonner*, dans la bannière, termine l'opération.

## Implémentation (`nexora-git`)

- Git est exécuté **en ligne de commande uniquement** ([ADR-0007](./adr/0007-git-cli-uniquement.md)), par `nexora-process` : arguments séparés, `--`, références validées, aucune invite d'identifiants, écritures sérialisées.
- Parsers (porcelaine v2, historique, diff) testés sur des sorties enregistrées (`testdata/status`) et par des tests de propriétés (`proptest`).
- Le diff coloré est une vue GPUI : coloration `syntect`, différences intra-ligne `imara-diff`, images affichées par GPUI (SVG toujours exclu des diffs).
