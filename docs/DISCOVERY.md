# Découverte des projets

La découverte recherche les **dépôts GitHub** de l'ordinateur. Elle se lance **toute seule à chaque ouverture de NEXORA**, en arrière-plan, et peut être relancée sans redémarrer (bouton « Refresh » de la vue *Projects*, ou commande « Refresh GitHub projects »). Le scan ne fait **que lire** : aucun fichier n'est créé ou modifié, et aucune donnée ne quitte l'ordinateur. Seuls les dépôts dont le remote principal est sur `github.com` sont gardés ; les autres dépôts et les dossiers sans Git ne sont pas importés. Un dossier peut être ajouté à la main, qu'il soit sur GitHub ou non.

## Modes

| Mode | Racines parcourues |
|---|---|
| `full_computer` (défaut) | Le dossier de l'utilisateur d'abord, puis chaque volume inclus. Le volume système est parcouru en dernier, sans repasser par le dossier de l'utilisateur. Les nouveaux disques fixes sont inclus ; les disques amovibles et réseau ne le sont pas |
| `selected_roots` | Les dossiers choisis par l'utilisateur. Un dossier contenu dans un autre est ignoré, ainsi qu'un dossier situé dans une exclusion système ou de l'utilisateur. Une exclusion par défaut (cache…) n'empêche pas un dossier choisi explicitement |

Les volumes sont parcourus en parallèle, les racines d'un même volume l'une après l'autre. Concurrence par volume : SSD → entre 2 et 4 travailleurs (moitié des cœurs) ; disque dur → 1 ; inconnu → 2 ; le paramètre `discovery.concurrency` la remplace.

## Exclusions

| Source | Règles |
|---|---|
| Système | Windows : `%SystemRoot%`, `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%ProgramData%`, et à la racine de chaque volume `$Recycle.Bin`, `System Volume Information`, `Recovery`, `PerfLogs`, `Windows.old`… Linux et macOS : `/proc`, `/sys`, `/dev`, `/run`, `/snap`, `/System`… |
| Par défaut, nom à tout niveau | `node_modules`, `bower_components`, `jspm_packages`, `.pnpm-store`, `.venv`, `venv`, `__pycache__`, `.tox`, `.mypy_cache`, `.pytest_cache`, `.ruff_cache`, `.gradle`, `.idea`, `.vs`, `.terraform`, `.rustup`, `.npm`, `.yarn-cache` |
| Par défaut, dans un projet seulement | `target`, `dist`, `build`, `out`, `.next`, `.nuxt`, `.svelte-kit`, `.output`, `.angular`, `.turbo`, `Pods`, `DerivedData`, `obj`, `bin` |
| Par défaut, fin de chemin | Caches et outils : `AppData\Local\Temp`, `AppData\Local\Packages`, `AppData\Local\Microsoft`, caches des navigateurs et des gestionnaires de paquets, `go\pkg\mod`, `.cargo\registry`, `.m2\repository`, `.cache`, `.vscode\extensions`… ; les dossiers de NEXORA |
| Utilisateur | Dossiers exclus depuis la vue *Projects* (action « Exclude this folder from scans ») |
| Fichier `.nexora-ignore` | Un dossier qui contient ce fichier n'est pas parcouru (sauf s'il est lui-même une racine) |

La comparaison ignore la casse sous Windows et macOS. Les motifs avec jokers (globs) ne sont pas encore pris en charge.

## Parcours

- Priorité CPU et E/S basse ([ADR-0006](./adr/0006-walker-maison.md)).
- Pas de lecture du contenu des fichiers, sauf les petits fichiers de métadonnées des dépôts (`HEAD`, `config`, `commondir`, `.git` d'un sous-module) et `package.json` (1 Mo au plus) pour les frameworks. Un fichier à la demande (OneDrive) n'est jamais lu.
- Les liens symboliques et les jonctions ne sont pas suivis (option `discovery.followSymlinks`) ; s'ils le sont, une boucle est détectée par l'identifiant unique du dossier.
- Profondeur maximale : `discovery.maxDepth` (64).
- Accès refusé : compté et ignoré ; un échantillon de 50 erreurs est gardé pour le diagnostic. Jamais d'élévation de privilèges.
- Pause, reprise et annulation passent par la tâche de fond `discovery.scan` ; les projets déjà trouvés sont conservés en cas d'annulation. Les points de reprise après redémarrage ne sont pas encore enregistrés : un scan interrompu par la fermeture de l'application est marqué `cancelled` au lancement suivant.

## Détection

| Type | Règle |
|---|---|
| Dépôt | Dossier `.git` contenant `HEAD` et `objects` (ou `commondir`) |
| Worktree | Fichier `.git` (`gitdir: …`) dont le dossier Git contient `commondir` |
| Sous-module | Fichier `.git` sans `commondir` |
| Dépôt nu | Dossier contenant `HEAD`, `config`, `objects` et `refs`, dont la configuration indique `core.bare` (option `discovery.includeBare`) |
| Projet sans Git | Jamais importé par le scan ; ajouté seulement à la main |

Un dépôt n'est pas parcouru plus profondément, sauf avec `discovery.nestedRepositories`. Dans un projet, seuls les dépôts imbriqués sont recherchés.

Les informations Git sont lues sans lancer `git` : branche ou commit de `HEAD` (`internal/git/config`), remotes de la configuration avec `url.<base>.insteadOf`, inclusions de configuration signalées. Les URL de remotes sont analysées par `internal/github/remoteurl` (GitHub, GitHub Enterprise `*.ghe.com`, GitLab, Bitbucket, Azure DevOps, autre, local) ; les identifiants qu'elles contiennent sont retirés avant l'enregistrement. Le remote principal est `origin`, sinon le premier.

Les technologies viennent de la table des marqueurs (`internal/projects/markers.go`) et des dépendances de `package.json` (React, Vue, Svelte, Next.js, Vite, Electron, Tauri, Wails…).

## Rapprochement

Les résultats sont enregistrés par lots (200 projets ou 500 ms) :

- un chemin déjà connu est mis à jour (et réactivé s'il était `missing` ou `volume_unavailable`) ;
- un chemin ignoré par l'utilisateur n'est jamais ajouté ;
- après une racine parcourue jusqu'au bout, un projet de cette racine non revu dont le chemin n'existe plus passe en `missing` (jamais supprimé) ;
- au début d'un scan complet, les projets d'un volume absent passent en `volume_unavailable` ;
- les clones d'un même dépôt (même hôte, propriétaire et nom) sont comptés, sans être fusionnés.

## Interface

- **Vue *Projects*** (`/projects`) : dépôts GitHub trouvés et dossiers ajoutés à la main (badge « Added manually »), filtre « Missing », progression de la recherche. Boutons « Refresh » (relance la recherche) et « Add a folder » (sélecteur de dossier natif). Actions par projet : exclure le dossier des analyses, masquer dans NEXORA (confirmation), supprimer de l'ordinateur (voir plus bas).
- Il n'y a pas d'assistant de premier lancement ni de vue de détail des analyses : le mode, les disques et les options gardent leurs valeurs par défaut (tout l'ordinateur, disques fixes).
- **Barre de statut** : recherche en cours (projets GitHub trouvés) ou « Projects up to date » ; clic vers *Projects*.
- **Palette** : « Refresh GitHub projects ».

## Ajout à la main

`DiscoveryService.AddProject(path)` ajoute n'importe quel dossier (chemin validé par `pathguard`, dossier existant, pas un disque entier). Ses informations Git sont lues s'il s'agit d'un dépôt. Un chemin masqué auparavant est de nouveau affiché. Un dossier ajouté à la main reste listé même s'il n'est pas sur GitHub.

## Suppression de l'ordinateur

« Delete from this computer… » envoie le dossier du projet dans la **Corbeille** de Windows (`SHFileOperationW` avec annulation possible), puis le retire de NEXORA :

- confirmation obligatoire : il faut taper le nom du projet ; la fenêtre rappelle que les commits non poussés, les modifications non commitées et les fichiers ignorés de cette copie partent avec elle ;
- si le dossier est trop volumineux pour la Corbeille, Windows demande avant de le supprimer définitivement ; refuser annule l'opération (`CANCELLED`) ;
- refusé (`PROJECT_DELETE_REFUSED`) pour un disque entier, le dossier utilisateur ou l'un de ses parents, les dossiers de NEXORA, un lien ou une jonction, et un dossier trouvé par le scan qui n'est plus un dépôt Git ;
- seul un projet connu peut être supprimé (identifiant, jamais un chemin libre) ;
- disponible sous Windows uniquement (`UNSUPPORTED_PLATFORM` ailleurs).

## Développement

En build de développement, `NEXORA_DISCOVERY_ROOTS` (chemins séparés par le séparateur de liste du système) force le mode `selected_roots` sur ces dossiers.
