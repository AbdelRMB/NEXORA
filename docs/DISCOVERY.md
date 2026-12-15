# Découverte des projets

La découverte parcourt les disques de l'ordinateur (ou des dossiers choisis) pour trouver les dépôts Git et les projets. Elle ne fait **que lire** : aucun fichier n'est créé, modifié ou ouvert en écriture, et aucune donnée ne quitte l'ordinateur. Elle est lancée par l'utilisateur (assistant de premier lancement, vue *Projects › Discovery*, palette de commandes).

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
| Utilisateur | Dossiers exclus depuis la vue Découverte (action « Exclude this folder from scans ») |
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
| Projet sans Git | Au moins un marqueur fort (`package.json`, `go.mod`, `Cargo.toml`, `pyproject.toml`, `pom.xml`, `*.csproj`, `composer.json`…) (option `discovery.detectNonGit`) |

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

- **Assistant de premier lancement** : affiché tant que `discovery.onboarded` vaut `false`. Il explique le scan, propose le mode, les disques ou les dossiers, les options, puis lance le scan. « Not now » le ferme définitivement.
- **Vue *Projects › Discovery*** (`/projects/discovery`, ouverte par `/projects` en attendant le gestionnaire de projets) : progression par racine, projets trouvés (filtres GitHub, autre Git, sans Git, disparus ; clones ; technologies), disques à inclure, historique des scans. Actions : exclure un dossier, retirer un projet de NEXORA (confirmation).
- **Barre de statut** : état du scan, nombre de projets et de dossiers ; clic vers la vue.
- **Palette** : « Open project discovery », « Scan the computer for projects ».

## Développement

En build de développement, `NEXORA_DISCOVERY_ROOTS` (chemins séparés par le séparateur de liste du système) force le mode `selected_roots` sur ces dossiers.
