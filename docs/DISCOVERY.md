# Découverte des projets

La découverte recherche les **dépôts GitHub** de l'ordinateur. Elle se lance **toute seule à chaque ouverture de NEXORA**, en arrière-plan, et peut être relancée sans redémarrer (bouton « Refresh » de la vue *Projects*, ou commande « Refresh GitHub projects »). Le scan ne fait **que lire** : aucun fichier n'est créé ou modifié, et aucune donnée ne quitte l'ordinateur. Seuls les dépôts dont le remote principal est sur `github.com` sont gardés ; les autres dépôts et les dossiers sans Git ne sont pas importés. Un dossier peut être ajouté à la main, qu'il soit sur GitHub ou non.

## Modes

| Mode | Racines parcourues |
|---|---|
| `full_computer` (défaut) | Le dossier de l'utilisateur d'abord, puis chaque volume inclus. Le volume système est parcouru en dernier, sans repasser par le dossier de l'utilisateur. Les nouveaux disques fixes sont inclus ; les disques amovibles et réseau ne le sont pas |
| `selected_roots` | Les dossiers choisis par l'utilisateur. Un dossier contenu dans un autre est ignoré, ainsi qu'un dossier situé dans une exclusion système ou de l'utilisateur. Une exclusion par défaut (cache…) n'empêche pas un dossier choisi explicitement |

Les volumes sont parcourus en parallèle, les racines d'un même volume l'une après l'autre. Concurrence par volume : SSD → entre 2 et 4 travailleurs (moitié des cœurs) ; disque dur → 1 ; inconnu → 2 ; le paramètre `discovery.concurrency` la remplace.

Un volume monté dans un dossier (point de montage NTFS, sans lettre) est un volume comme un autre : il a sa ligne et son inclusion. Le parcours du volume qui contient ce dossier n'y entre pas, donc rien n'est lu deux fois.

## WSL

Chaque distribution WSL (`wsl.exe -l -q`, demandé une fois par session) apparaît parmi les volumes de *Settings › Projects*, exclue par défaut. Une fois incluse, seul `\\wsl.localhost\<distribution>\home` est parcouru, comme un lecteur réseau : délai par lecture, jamais de feuille sautée. Lister les distributions ne les démarre pas ; les parcourir, si. Deux dossiers dont les noms ne diffèrent que par la casse sont pris pour un seul.

## Scans suivants

Créer un fichier ou un dossier, `.git` compris, change la date de modification du dossier qui le reçoit, et d'aucun autre. Une date inchangée ne dit donc rien de ce qui se trouve plus bas. La règle de ce qui peut être sauté en découle :

- seule une **feuille** est sautée : un dossier sans sous-dossier à parcourir, sans dépôt ni projet, dont la date n'a pas changé depuis le dernier scan. Tous les autres dossiers sont lus à nouveau, et les dépôts connus sont donc toujours relus ;
- la date est demandée au dossier lui-même : celle que Windows donne en listant le parent est une copie périmée ;
- un dossier modifié moins de 2 secondes avant le scan n'est pas retenu ;
- rien n'est sauté si les options, les exclusions ou la racine ont changé, sur un disque réseau, sur un système de fichiers autre que NTFS et ReFS (FAT ne tient pas ces dates), quand les liens sont suivis, et au moins une fois tous les 7 jours : un outil de copie peut rendre à un dossier son ancienne date ;
- seuls les scans automatiques (ouverture, scan planifié) sautent des feuilles. Une recherche demandée lit tout.

Les feuilles d'une racine sont gardées dans `<cache>\scan\*.leaves` : 8 octets par dossier (empreinte du chemin et de la date), 4 millions au plus. Ces fichiers peuvent être supprimés sans risque.

## Exclusions

| Source | Règles |
|---|---|
| Système | Windows : `%SystemRoot%`, `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%ProgramData%`, et à la racine de chaque volume `$Recycle.Bin`, `System Volume Information`, `Recovery`, `PerfLogs`, `Windows.old`… Linux et macOS : `/proc`, `/sys`, `/dev`, `/run`, `/snap`, `/System`… |
| Par défaut, nom à tout niveau | `node_modules`, `bower_components`, `jspm_packages`, `.pnpm-store`, `.venv`, `venv`, `__pycache__`, `.tox`, `.mypy_cache`, `.pytest_cache`, `.ruff_cache`, `.gradle`, `.idea`, `.vs`, `.terraform`, `.rustup`, `.npm`, `.yarn-cache` |
| Par défaut, dans un projet seulement | `target`, `dist`, `build`, `out`, `.next`, `.nuxt`, `.svelte-kit`, `.output`, `.angular`, `.turbo`, `Pods`, `DerivedData`, `obj`, `bin` |
| Par défaut, fin de chemin | Caches et outils : `AppData\Local\Temp`, `AppData\Local\Packages`, `AppData\Local\Microsoft`, caches des navigateurs et des gestionnaires de paquets, `go\pkg\mod`, `.cargo\registry`, `.m2\repository`, `.cache`, `.vscode\extensions`… ; les dossiers de NEXORA |
| Utilisateur | Ajoutées dans *Settings › Projects* ou par « Exclude this folder from scans » (vue *Projects*) |
| Fichier `.nexora-ignore` | Un dossier qui contient ce fichier n'est pas parcouru (sauf s'il est lui-même une racine) |

**Règles de l'utilisateur** (*Settings › Projects*) :

| Type | Exemple | Effet |
|---|---|---|
| `path` | `D:\Archives` | Ce dossier et tout ce qu'il contient (chemin absolu, validé par `pathguard`) |
| `name` | `backup` | Tout dossier portant ce nom (sans séparateur) |
| `glob` | `**/old-*`, `tmp-??` | Le chemin entier du dossier : `*` et `?` dans un nom, `**` sur plusieurs dossiers ; un motif relatif s'applique à tout niveau ; un `/**` final est ignoré (le dossier est sauté avec tout son contenu) |

Une règle `name` ou `glob` peut être limitée à un dossier (un volume, un dossier de projets) : elle ne s'applique alors qu'à l'intérieur. Motif et dossier : 1 024 caractères au plus. Les règles sont compilées en un seul filtre : noms, sorties de build et chemins par tables de hachage, fins de chemin et globs un par un, règles limitées regroupées par dossier.

Chaque règle **par défaut ou système** peut être désactivée individuellement (`SetDefaultExclusion`) ; désactiver une règle système demande une confirmation (ces dossiers contiennent des milliers de fichiers et aucun projet). Seules les règles désactivées sont enregistrées.

« Ce dossier serait-il ignoré ? » (`TestExclusion`) indique la règle qui ignore un chemin, ou celle d'un de ses parents.

La comparaison ignore la casse sous Windows et macOS.

## Parcours

- Priorité CPU et E/S basse ([ADR-0006](./adr/0006-walker-maison.md)).
- Pas de lecture du contenu des fichiers, sauf les petits fichiers de métadonnées des dépôts (`HEAD`, `config`, `commondir`, `.git` d'un sous-module) et `package.json` (1 Mo au plus) pour les frameworks. Un fichier à la demande (OneDrive) n'est jamais lu.
- Les liens symboliques et les jonctions ne sont pas suivis (option `discovery.followSymlinks`) ; s'ils le sont, une boucle est détectée par l'identifiant unique du dossier.
- Profondeur maximale : `discovery.maxDepth` (64).
- Accès refusé : compté et ignoré ; un échantillon de 50 erreurs est gardé pour le diagnostic. Jamais d'élévation de privilèges.
- Pause, reprise et annulation passent par la tâche de fond `discovery.scan` ; les projets déjà trouvés sont conservés en cas d'annulation. Il n'y a pas de point de reprise après redémarrage : un scan interrompu par la fermeture de l'application est marqué `cancelled`, et le scan suivant (au lancement) parcourt tout à nouveau.
- **Lecteurs réseau** : chaque lecture de dossier a un délai de 10 s ; un dossier qui ne répond pas est compté en erreur et sauté. Après 3 délais dépassés d'affilée, le lecteur est considéré comme perdu.
- **Disque perdu** : si la racine d'un disque disparaît pendant le parcours (clé débranchée, réseau coupé), le parcours de ce disque s'arrête proprement (état `unavailable`) ; ses projets ne sont pas marqués disparus.
- Les disques amovibles et réseau ne sont pas parcourus par défaut ; chacun peut être inclus dans *Settings › Projects*.

## Détection

| Type | Règle |
|---|---|
| Dépôt | Dossier `.git` contenant `HEAD` et `objects` (ou `commondir`) |
| Worktree | Fichier `.git` (`gitdir: …`) dont le dossier Git contient `commondir` |
| Sous-module | Lu dans le `.gitmodules` du dépôt parent (chemins qui sortent du dépôt ignorés, 256 au plus) ; seuls les sous-modules récupérés (avec leur `.git`) sont gardés. Rattaché à son dépôt (`parent_project_id`) : la liste des projets ne l'affiche pas, la ligne du dépôt indique « N sous-modules ». Avec `discovery.submodulesAsProjects`, listé comme un projet à part. Gardé quel que soit son remote si son dépôt est sur GitHub |
| Dépôt nu | Dossier contenant `HEAD`, `config`, `objects` et `refs`, dont la configuration indique `core.bare` (option `discovery.includeBare`) |
| Projet sans Git | Jamais importé par le scan ; ajouté seulement à la main |

Un dépôt n'est pas parcouru plus profondément, sauf avec `discovery.nestedRepositories`. Dans un projet, seuls les dépôts imbriqués sont recherchés.

Les informations Git sont lues sans lancer `git` : branche ou commit de `HEAD` (`nexora-git`, module `config`), remotes de la configuration avec `url.<base>.insteadOf`, inclusions de configuration signalées. Les URL de remotes sont analysées par `internal/github/remoteurl` (GitHub, GitHub Enterprise `*.ghe.com`, GitLab, Bitbucket, Azure DevOps, autre, local) ; les identifiants qu'elles contiennent sont retirés avant l'enregistrement. Le remote principal est `origin`, sinon le premier.

Les technologies viennent de la table des marqueurs (`nexora-projects`, module `markers`) et des dépendances de `package.json` (React, Vue, Svelte, Next.js, Vite, Electron, Tauri, Wails…).

**Monorepos** (`nexora-projects`) : `pnpm-workspace.yaml` (liste `packages`, négations `!`), champ `workspaces` de `package.json` (liste ou objet `packages`), `go.work` (`use`), `Cargo.toml` (`members` de `[workspace]`), `settings.gradle(.kts)` (`include`, `:a:b` = dossier `a/b`). Les motifs sont développés d'un niveau ; seuls les dossiers existants du projet sont gardés (500 au plus). La détection ne s'exécute que si l'un de ces fichiers existe. La liste affiche « Monorepo pnpm · N modules », la liste des modules en infobulle.

**Langage principal** (`nexora-projects`, module `language`) : extensions d'un échantillon des fichiers du projet (5 000 au plus, profondeur 6), sans ouvrir aucun fichier ; dossiers cachés, de dépendances et de build sautés, ainsi que les noms et chemins simples du `.gitignore` racine (négations non prises en charge). Un marqueur (`go.mod`, `package.json`…) ajoute à son langage un bonus d'un dixième des fichiers vus (10 au moins). Calculé en tâche de fond (`discovery.languages`, 100 projets toutes les 5 minutes, favoris et projets ouverts récemment d'abord), recalculé après 7 jours. Le langage choisi par l'utilisateur (`primary_language`) passe avant le langage détecté, qui passe avant les marqueurs.

## Rapprochement

Les résultats sont enregistrés par lots (200 projets ou 500 ms) :

- un chemin déjà connu est mis à jour (et réactivé s'il était `missing` ou `volume_unavailable`) ;
- un chemin ignoré par l'utilisateur n'est jamais ajouté ;
- après une racine parcourue jusqu'au bout, un projet de cette racine non revu dont le chemin n'existe plus passe en `missing` (jamais supprimé) ;
- au début d'un scan complet, les projets d'un volume absent passent en `volume_unavailable` ;
- les clones d'un même dépôt (même hôte, propriétaire et nom) sont comptés, sans être fusionnés.

## Interface

- **Vue *Projects*** (`/projects`) : dépôts GitHub trouvés et dossiers ajoutés à la main (badge « Added manually »), filtre « Missing », progression de la recherche. Boutons « Refresh » (relance la recherche) et « Add a folder » (sélecteur de dossier natif). Actions par projet : ouvrir dans le terminal, exclure le dossier des analyses, masquer dans NEXORA (confirmation), supprimer de l'ordinateur (voir plus bas).
- ***Settings › Projects*** (`/settings/projects`) : où chercher (tout l'ordinateur, avec l'inclusion de chaque disque, ou dossiers choisis) ; « parcourir maintenant » un disque ou un dossier ; exclusions (ajout, test d'un chemin, règles par défaut désactivables) ; projets masqués (« Show again ») ; travail en arrière-plan ; options ; réinitialisation des réglages de recherche (les exclusions, dossiers choisis et projets masqués sont conservés).
- Il n'y a pas d'assistant de premier lancement ni de vue de détail des analyses.
- **Barre de statut** : recherche en cours (projets GitHub trouvés) ou « Projects up to date » ; clic vers *Projects*.
- **Palette** : « Refresh GitHub projects », « Search a folder for projects… » (scan ciblé d'un dossier ou d'un disque choisi).

## Travail en arrière-plan

Tant que NEXORA est ouvert, un planificateur (`jobs.Scheduler`, vérification toutes les 30 s) tient la liste à jour sans re-scan :

| Tâche | Quand | Effet |
|---|---|---|
| Vérification des projets connus (`Verify`) | 30 s après le lancement, puis toutes les `discovery.verifyInterval` minutes (15) ; jamais pendant un scan | Chaque projet actif ou disparu : dossier disparu → `missing` (ou `volume_unavailable` si tout le disque manque), dossier revenu → actif ; branche, commit, remotes, technologies et monorepo relus. Événement `discovery.projectsVerified` |
| Surveillance en direct | Liste mise à jour chaque minute et à chaque favori ajouté ou retiré | `fsnotify` sur le dossier du projet, son dossier Git et `refs/heads` des dépôts favoris puis ouverts récemment (`discovery.watchLimit`, 100). Un changement de `HEAD`, `index`, `config`, `packed-refs`, d'une branche ou d'un marqueur est regroupé sur 300 ms, puis relit le statut Git du dépôt (et ses technologies si un marqueur a changé) |
| Scan complet planifié | Toutes les `discovery.rescanInterval` heures (24) ; par défaut seulement après 5 minutes sans saisie et sur secteur | Le même scan qu'au lancement |
| Langages | 1 min après le lancement, puis toutes les 5 min | Voir *Langage principal* |
| Régulation du scan en cours | Toutes les 30 s | Sur batterie : pause, puis reprise sur secteur (`discovery.pauseOnBattery`). Ordinateur occupé (saisie depuis moins de 30 s et processeurs chargés à 70 % ou plus) : chaque dossier attend 2 ms (`discovery.throttleWhenBusy`) |

**Scan ciblé** (mode `targeted`) : parcourt un seul disque ou dossier, sur demande, avec les autres réglages.

## Ajout à la main

L'ajout manuel d'un projet accepte n'importe quel dossier (chemin validé par `pathguard`, dossier existant, pas un disque entier), même hors des racines ou dans un dossier exclu. Ses informations Git sont lues s'il s'agit d'un dépôt. Un chemin masqué auparavant est de nouveau affiché. Un dossier ajouté à la main reste listé après les scans, même s'il n'est pas sur GitHub.

## Projets masqués

« Hide in NEXORA » retire un projet et enregistre son chemin : les scans ne l'ajoutent plus. *Settings › Projects* liste ces chemins (`IgnoredPaths`) ; « Show again » (`RestoreIgnored`) les rétablit : le projet revient aussitôt si son dossier existe encore, sinon le chemin est seulement oublié.

## Suppression de l'ordinateur

« Delete from this computer… » envoie le dossier du projet dans la **Corbeille** de Windows (`SHFileOperationW` avec annulation possible), puis le retire de NEXORA :

- confirmation obligatoire : il faut taper le nom du projet ; la fenêtre rappelle que les commits non poussés, les modifications non commitées et les fichiers ignorés de cette copie partent avec elle ;
- si le dossier est trop volumineux pour la Corbeille, Windows demande avant de le supprimer définitivement ; refuser annule l'opération (`CANCELLED`) ;
- refusé (`PROJECT_DELETE_REFUSED`) pour un disque entier, le dossier utilisateur ou l'un de ses parents, les dossiers de NEXORA, un lien ou une jonction, et un dossier trouvé par le scan qui n'est plus un dépôt Git ;
- seul un projet connu peut être supprimé (identifiant, jamais un chemin libre) ;
- disponible sous Windows uniquement (`UNSUPPORTED_PLATFORM` ailleurs).

## Déplacement dans le dossier des dépôts

« Déplacer dans le dossier des dépôts… », au clic droit sur un ou plusieurs projets (liste, cartes, vue du projet, tableau GitHub), rassemble leurs dossiers dans celui des paramètres (`github.folder`). L'action n'apparaît que pour un projet présent et situé ailleurs :

- une confirmation montre la destination ; l'opération est une tâche (`projects.move`) ;
- sur le même disque, le dossier est renommé ; depuis un autre, il est copié sous un nom provisoire, vérifié fichier par fichier (taille), renommé, enregistré, puis l'original part à la **Corbeille** ; si elle le refuse, il reste en place et l'application le dit ;
- en cas d'échec ou d'annulation, le projet reste où il était ;
- les liens internes suivent, les projets contenus dans le dossier sont mis à jour et les worktrees du dépôt sont raccordés ;
- refusé (`PROJECT_MOVE_REFUSED`) pour un disque entier, le dossier utilisateur ou l'un de ses parents, les dossiers de NEXORA, un lien, un worktree ou un sous-module, et un dossier qui contient celui des dépôts ; `CONFLICT` si un dossier du même nom y existe déjà ;
- `PROJECT_IN_USE` si un terminal ou un programme utilise le dossier ; NEXORA suspend sa propre surveillance pendant le déplacement.

## Développement

En build de développement, `NEXORA_DISCOVERY_ROOTS` (chemins séparés par le séparateur de liste du système) force le mode `selected_roots` sur ces dossiers.

## Implémentation (`nexora-discovery`)

- Parcours parallèle écrit dans le projet ([ADR-0006](./adr/0006-walker-maison.md)) : plan de scan, exclusions, élagage, concurrence bornée, priorité basse, lecture seule.
- Les appels Windows (volumes, attributs OneDrive, identifiant de fichier, priorité E/S) passent par `nexora-platform` (crate `windows`).
- La surveillance des dépôts utilise `notify`.
- Les tests créent des arborescences synthétiques (jonctions, dossiers interdits) dans des dossiers temporaires.
