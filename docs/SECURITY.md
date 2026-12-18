# Sécurité — mesures implémentées

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md), interface avec GPUI : [ADR-0012](./adr/0012-interface-gpui.md)) : ce document décrit la version actuelle (Go, Wails, React). La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

Ce document décrit les protections **réellement en place**. La politique de signalement des vulnérabilités est dans [../SECURITY.md](../SECURITY.md) ; les exigences prévues sont dans le README (section 18).

## Surface IPC

Wails n'a pas de système de permissions : toute méthode d'un service lié est appelable par le frontend. Règles :

- seuls les services de `internal/app` sont liés, et `cmd/nexora` lie exactement ceux déclarés dans `app.BoundServiceTypes()` (vérifié par un test) ;
- aucune méthode générique (lecture d'un fichier arbitraire, exécution d'une commande) ;
- chaque méthode valide ses entrées côté Go (identifiants, listes bornées, valeurs des paramètres) ;
- une erreur renvoyée au frontend ne contient que son code, ses paramètres et `retryable` (`app.MarshalError`) : le message de la cause, qui peut contenir un chemin ou une sortie de commande, reste dans le log ;
- `AppService.LogFrontend` accepte trois niveaux, tronque le message à 4 Ko et le fait passer par le masquage des secrets.

La liste ci-dessous est générée par `task generate` (`go run ./scripts/ipcsurface`) ; la CI échoue si elle n'est pas à jour. Toute ligne ajoutée doit être revue en Pull Request.

<!-- ipc-surface:begin -->
| Service | Méthode | Paramètres | Retour |
|---|---|---|---|
| `AppService` | `Info` | — | `dto.AppInfo` |
| `AppService` | `LogFrontend` | `context.Context`, `string`, `string` | `error` |
| `SettingsService` | `GetAll` | — | `map[string]interface {}` |
| `SettingsService` | `Reset` | `context.Context`, `[]string` | `error` |
| `SettingsService` | `Schema` | — | `[]dto.SettingDefinition` |
| `SettingsService` | `Set` | `context.Context`, `map[string]interface {}` | `error` |
| `JobsService` | `Cancel` | `context.Context`, `string` | `error` |
| `JobsService` | `List` | — | `[]dto.Job` |
| `JobsService` | `Pause` | `context.Context`, `string` | `error` |
| `JobsService` | `Resume` | `context.Context`, `string` | `error` |
| `DiscoveryService` | `AddExclusion` | `context.Context`, `string`, `string`, `string` | `string`, `error` |
| `DiscoveryService` | `AddProject` | `context.Context`, `string` | `string`, `error` |
| `DiscoveryService` | `AddRoot` | `context.Context`, `string` | `error` |
| `DiscoveryService` | `Cancel` | `context.Context` | `error` |
| `DiscoveryService` | `DeleteFromDisk` | `context.Context`, `string` | `error` |
| `DiscoveryService` | `ExcludePath` | `context.Context`, `string` | `error` |
| `DiscoveryService` | `Exclusions` | `context.Context` | `[]discovery.Exclusion`, `error` |
| `DiscoveryService` | `IgnoreProject` | `context.Context`, `string` | `error` |
| `DiscoveryService` | `IgnoredPaths` | `context.Context` | `[]discovery.IgnoredPath`, `error` |
| `DiscoveryService` | `Pause` | `context.Context` | `error` |
| `DiscoveryService` | `RemoveExclusion` | `context.Context`, `string` | `error` |
| `DiscoveryService` | `RemoveRoot` | `context.Context`, `string` | `error` |
| `DiscoveryService` | `RestoreIgnored` | `context.Context`, `string` | `string`, `error` |
| `DiscoveryService` | `Resume` | `context.Context` | `error` |
| `DiscoveryService` | `Roots` | `context.Context` | `[]dto.DiscoveryRoot`, `error` |
| `DiscoveryService` | `Runs` | `context.Context` | `[]dto.DiscoveryRun`, `error` |
| `DiscoveryService` | `ScanFolder` | `context.Context`, `string` | `string`, `error` |
| `DiscoveryService` | `SetDefaultExclusion` | `context.Context`, `string`, `string`, `bool` | `error` |
| `DiscoveryService` | `SetVolumeIncluded` | `context.Context`, `string`, `bool` | `error` |
| `DiscoveryService` | `Start` | `context.Context` | `string`, `error` |
| `DiscoveryService` | `Status` | — | `dto.DiscoveryStatus` |
| `DiscoveryService` | `TestExclusion` | `context.Context`, `string` | `dto.ExclusionTest`, `error` |
| `DiscoveryService` | `Volumes` | `context.Context` | `[]dto.DiscoveryVolume`, `error` |
| `ProjectsService` | `Activity` | `context.Context`, `string` | `[]dto.Activity`, `error` |
| `ProjectsService` | `CreateTag` | `context.Context`, `string`, `string`, `[]string` | `dto.Tag`, `error` |
| `ProjectsService` | `DeleteTag` | `context.Context`, `string` | `error` |
| `ProjectsService` | `Editors` | `context.Context` | `[]dto.Editor`, `error` |
| `ProjectsService` | `Get` | `context.Context`, `string` | `dto.Project`, `error` |
| `ProjectsService` | `List` | `context.Context`, `dto.ProjectFilter` | `dto.ProjectPage`, `error` |
| `ProjectsService` | `MergeTags` | `context.Context`, `string`, `string` | `error` |
| `ProjectsService` | `Open` | `context.Context`, `string`, `string` | `error` |
| `ProjectsService` | `OpenFile` | `context.Context`, `string`, `string` | `error` |
| `ProjectsService` | `Relocate` | `context.Context`, `string`, `string` | `error` |
| `ProjectsService` | `Remove` | `context.Context`, `[]string`, `bool` | `error` |
| `ProjectsService` | `SetFavorite` | `context.Context`, `string`, `bool` | `error` |
| `ProjectsService` | `SetFavorites` | `context.Context`, `[]string`, `bool` | `error` |
| `ProjectsService` | `SetStatus` | `context.Context`, `[]string`, `string` | `error` |
| `ProjectsService` | `SetTag` | `context.Context`, `[]string`, `string`, `bool` | `error` |
| `ProjectsService` | `Tags` | `context.Context` | `[]dto.Tag`, `error` |
| `ProjectsService` | `Update` | `context.Context`, `string`, `dto.ProjectMetadata` | `error` |
| `ProjectsService` | `UpdateTag` | `context.Context`, `string`, `string`, `string` | `error` |
| `GitService` | `Branches` | `context.Context`, `string` | `[]dto.GitBranch`, `error` |
| `GitService` | `CherryPick` | `context.Context`, `string`, `string` | `error` |
| `GitService` | `Commit` | `context.Context`, `string`, `string`, `bool` | `string`, `error` |
| `GitService` | `CommitDetail` | `context.Context`, `string`, `string` | `dto.GitCommitDetail`, `error` |
| `GitService` | `CommitWarnings` | `context.Context`, `string` | `[]dto.GitWarning`, `error` |
| `GitService` | `CompareBranches` | `context.Context`, `string`, `string`, `string` | `dto.GitBranchComparison`, `error` |
| `GitService` | `ContinueOperation` | `context.Context`, `string`, `bool` | `error` |
| `GitService` | `CreateBranch` | `context.Context`, `string`, `string`, `string`, `bool` | `error` |
| `GitService` | `CreateTag` | `context.Context`, `string`, `string`, `string`, `string` | `error` |
| `GitService` | `DeleteBranch` | `context.Context`, `string`, `string`, `bool` | `error` |
| `GitService` | `DeleteRemoteBranch` | `context.Context`, `string`, `string` | `error` |
| `GitService` | `Details` | `context.Context`, `string` | `dto.GitDetails`, `error` |
| `GitService` | `Diff` | `context.Context`, `string`, `dto.GitDiffRequest` | `dto.GitDiff`, `error` |
| `GitService` | `Discard` | `context.Context`, `string`, `[]string`, `[]string`, `bool` | `error` |
| `GitService` | `Fetch` | `context.Context`, `string`, `string` | `error` |
| `GitService` | `FetchMany` | `context.Context`, `[]string` | `string`, `error` |
| `GitService` | `Ignore` | `context.Context`, `string`, `string` | `error` |
| `GitService` | `Images` | `context.Context`, `string`, `string`, `bool` | `dto.GitImages`, `error` |
| `GitService` | `Info` | `context.Context` | `dto.GitInfo` |
| `GitService` | `LeftChanges` | `context.Context`, `string` | `int`, `error` |
| `GitService` | `Log` | `context.Context`, `string`, `dto.GitLogRequest` | `[]dto.GitCommit`, `error` |
| `GitService` | `Merge` | `context.Context`, `string`, `string`, `bool` | `error` |
| `GitService` | `Pull` | `context.Context`, `string`, `bool` | `error` |
| `GitService` | `Push` | `context.Context`, `string`, `dto.GitPushRequest` | `error` |
| `GitService` | `Rebase` | `context.Context`, `string`, `string` | `error` |
| `GitService` | `Refresh` | `context.Context` | `string`, `error` |
| `GitService` | `RenameBranch` | `context.Context`, `string`, `string`, `string` | `error` |
| `GitService` | `RequestStatuses` | `context.Context`, `[]string` | `error` |
| `GitService` | `ResolveConflict` | `context.Context`, `string`, `string`, `string` | `error` |
| `GitService` | `Revert` | `context.Context`, `string`, `string` | `error` |
| `GitService` | `SetIdentity` | `context.Context`, `string`, `string`, `string`, `bool` | `error` |
| `GitService` | `Stage` | `context.Context`, `string`, `[]string` | `error` |
| `GitService` | `StageAll` | `context.Context`, `string` | `error` |
| `GitService` | `StashApply` | `context.Context`, `string`, `int`, `bool` | `error` |
| `GitService` | `StashDiff` | `context.Context`, `string`, `int` | `[]dto.GitFileDiff`, `error` |
| `GitService` | `StashDrop` | `context.Context`, `string`, `int` | `error` |
| `GitService` | `StashPush` | `context.Context`, `string`, `dto.GitStashRequest` | `error` |
| `GitService` | `Stashes` | `context.Context`, `string` | `[]dto.GitStash`, `error` |
| `GitService` | `Status` | `context.Context`, `string` | `dto.GitStatus`, `error` |
| `GitService` | `Switch` | `context.Context`, `string`, `string`, `bool`, `bool` | `error` |
| `GitService` | `UndoCommit` | `context.Context`, `string` | `error` |
| `GitService` | `Unstage` | `context.Context`, `string`, `[]string` | `error` |
| `TerminalService` | `Activity` | `context.Context` | `[]dto.TerminalActivity`, `error` |
| `TerminalService` | `ApproveStartup` | `context.Context`, `string` | `error` |
| `TerminalService` | `Close` | `context.Context`, `string` | `error` |
| `TerminalService` | `Commands` | `context.Context`, `string` | `[]dto.TerminalCommand`, `error` |
| `TerminalService` | `ConfirmClose` | `context.Context` | `error` |
| `TerminalService` | `DeleteCommand` | `context.Context`, `string` | `error` |
| `TerminalService` | `DeleteProfile` | `context.Context`, `string` | `error` |
| `TerminalService` | `DuplicateProfile` | `context.Context`, `string`, `string` | `dto.TerminalProfile`, `error` |
| `TerminalService` | `History` | `context.Context`, `string`, `int` | `[]dto.TerminalHistoryEntry`, `error` |
| `TerminalService` | `Layout` | `context.Context` | `dto.TerminalLayout`, `error` |
| `TerminalService` | `Open` | `context.Context`, `dto.TerminalOpenRequest` | `dto.TerminalSession`, `error` |
| `TerminalService` | `OpenPath` | `context.Context`, `string`, `string`, `int`, `int` | `error` |
| `TerminalService` | `Profiles` | `context.Context`, `string` | `[]dto.TerminalProfile`, `error` |
| `TerminalService` | `Rename` | `context.Context`, `string`, `string` | `error` |
| `TerminalService` | `ReorderProfiles` | `context.Context`, `[]string` | `error` |
| `TerminalService` | `Resize` | `context.Context`, `string`, `int`, `int` | `error` |
| `TerminalService` | `Restore` | `context.Context`, `dto.TerminalSavedSession`, `int`, `int` | `dto.TerminalSession`, `error` |
| `TerminalService` | `RunCommand` | `context.Context`, `dto.TerminalRunRequest` | `dto.TerminalSession`, `error` |
| `TerminalService` | `SaveCommand` | `context.Context`, `dto.TerminalCommand` | `dto.TerminalCommand`, `error` |
| `TerminalService` | `SaveLayout` | `context.Context`, `string`, `[]dto.TerminalSavedSession` | `error` |
| `TerminalService` | `SaveProfile` | `context.Context`, `dto.TerminalProfile` | `dto.TerminalProfile`, `error` |
| `TerminalService` | `Sessions` | `context.Context` | `[]dto.TerminalSession`, `error` |
| `TerminalService` | `Shells` | `context.Context` | `[]dto.TerminalShell`, `error` |
| `TerminalService` | `Start` | `context.Context`, `string`, `string`, `int`, `int` | `dto.TerminalSession`, `error` |
| `TerminalService` | `SuggestedCommands` | `context.Context`, `string` | `[]dto.TerminalSuggestion`, `error` |
| `TerminalService` | `SuggestedProfiles` | `context.Context`, `string` | `[]dto.TerminalProfile`, `error` |
| `BackupService` | `Create` | `context.Context` | `db.BackupFile`, `error` |
| `BackupService` | `List` | `context.Context` | `[]db.BackupFile`, `error` |
| `BackupService` | `Restore` | `context.Context`, `string` | `error` |
| `BackupService` | `Reveal` | `context.Context` | `error` |
| `GitHubService` | `Attribution` | `context.Context`, `string` | `dto.GitHubAttribution`, `error` |
| `GitHubService` | `Clone` | `context.Context`, `string`, `string`, `string` | `string`, `error` |
| `GitHubService` | `Collaborators` | `context.Context`, `string` | `[]dto.GitHubCollaborator`, `error` |
| `GitHubService` | `CreateRepository` | `context.Context`, `dto.GitHubCreateRequest` | `string`, `error` |
| `GitHubService` | `DeviceCancel` | `context.Context`, `string` | `error` |
| `GitHubService` | `DeviceStart` | `context.Context`, `[]string` | `dto.GitHubDevice`, `error` |
| `GitHubService` | `DeviceWait` | `context.Context`, `string` | `dto.GitHubAccount`, `error` |
| `GitHubService` | `Fork` | `context.Context`, `string`, `string` | `error` |
| `GitHubService` | `LoginWithToken` | `context.Context`, `string` | `dto.GitHubAccount`, `error` |
| `GitHubService` | `Logout` | `context.Context` | `error` |
| `GitHubService` | `Organizations` | `context.Context` | `[]dto.GitHubOrg`, `error` |
| `GitHubService` | `Project` | `context.Context`, `string` | `dto.GitHubRepo`, `error` |
| `GitHubService` | `Publish` | `context.Context`, `string`, `dto.GitHubPublishRequest` | `error` |
| `GitHubService` | `Refresh` | `context.Context`, `string` | `dto.GitHubRepo`, `error` |
| `GitHubService` | `RefreshAll` | `context.Context` | `string`, `error` |
| `GitHubService` | `Repositories` | `context.Context` | `dto.GitHubRepositories`, `error` |
| `GitHubService` | `Status` | `context.Context` | `dto.GitHubStatus`, `error` |
| `GitHubService` | `SyncFork` | `context.Context`, `string` | `error` |
| `GitHubService` | `UpdateRemoteURL` | `context.Context`, `string` | `error` |
| `GitHubService` | `UserRepositories` | `context.Context`, `bool` | `[]dto.GitHubRemoteRepo`, `error` |
<!-- ipc-surface:end -->

## Exécution de programmes

Tout programme externe est lancé par `internal/process` (`Runner.Run`) :

- aucun shell : le programme est résolu en chemin absolu par `exec.LookPath` et les arguments sont passés séparément ; un programme trouvé seulement dans le dossier courant est refusé (`exec.ErrDot`) ; un nom contenant un séparateur doit être un chemin absolu ;
- aucune fenêtre console (`CREATE_NO_WINDOW`) ;
- sous Windows, le processus démarre suspendu, est placé dans un Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) puis relancé : aucun processus enfant ne peut échapper à l'annulation ; sous Unix, groupe de processus dédié ;
- délai, taille de sortie et concurrence bornés ; environnement minimal possible (`CleanEnv`) ; le log contient le nom du programme et le nombre d'arguments, jamais leur valeur.

Les appelants placent `--` avant tout chemin fourni par l'utilisateur et valident les références Git.

### Terminal

Le terminal est le seul endroit où l'utilisateur fait exécuter ce qu'il veut, par le shell qu'il a choisi. Le reste est borné :

- `TerminalService.Open`, `Start`, `RunCommand` et `Restore` ne lancent qu'un shell détecté par NEXORA (ou le shell personnalisé des paramètres : chemin absolu d'un `.exe` ou `.com` existant), avec ses arguments fixes plus, éventuellement, ceux d'un **profil enregistré** ; le frontend transmet des identifiants (shell, projet, profil, commande), un titre et une taille, jamais un chemin ou un argument à lancer directement ;
- le dossier d'un terminal est le dossier personnel, celui d'un projet du catalogue, ou celui d'un profil : un sous-dossier de profil ou de commande est relatif au projet et vérifié par `pathguard` (ni `..`, ni lien qui sort du projet) ; un dossier personnalisé doit exister ; les variables d'un profil ont des noms validés et ne doivent pas contenir de secret (l'interface le rappelle) ;
- **consentement** : aucune commande n'est exécutée sans clic. Une commande enregistrée ne s'exécute sans dialogue que si l'empreinte SHA-256 de son texte a été approuvée (« Run and don't ask again ») ; modifier le texte efface l'approbation. Une commande détectée dans les fichiers du projet (`package.json`, `Makefile`, `Taskfile.yml`…) demande l'accord à chaque exécution et ne peut pas être retenue. Le backend refuse toute exécution non approuvée (`TERMINAL_CONSENT_REQUIRED`), quel que soit le frontend. Les commandes contenant un saut de ligne sont refusées ;
- la **commande de démarrage** d'un profil n'est saisie qu'après approbation de son empreinte ; la restauration au démarrage ne relance aucune commande (un terminal ouvert par une commande n'est pas restauré) et ne saisit les commandes de démarrage approuvées que si `terminal.runStartupOnRestore` est activé (désactivé par défaut) ;
- la sortie des terminaux restaurés (option activée par défaut, désactivable) est enregistrée dans la base locale, sans filtrage : un mot de passe affiché dans un terminal peut s'y retrouver. Les mots de passe tapés au clavier ne sont pas affichés par les shells et ne sont donc pas enregistrés ;
- les suggestions de commandes et de profils lisent seulement quelques fichiers du projet (`package.json`, `go.mod`, `Cargo.toml`, Compose, `Taskfile.yml`, `Makefile`, `pyproject.toml`), sans rien exécuter ;
- le pseudo-terminal (`process.StartPTY`) démarre le programme suspendu dans un Job Object `KILL_ON_JOB_CLOSE` : le shell et tous ses descendants meurent à la fermeture du terminal, à l'arrêt de NEXORA et si NEXORA plante ; les handles standard de NEXORA ne sont pas transmis ;
- la saisie et la sortie passent par le stream Wails `terminal`, servi par le serveur d'assets de la fenêtre : aucun port réseau, rien n'est joignable depuis un autre processus ; la première trame doit désigner une session ouverte ; le tampon de défilement (2 Mo par terminal) reste en mémoire et disparaît avec le terminal ;
- la sortie et la saisie ne sont jamais écrites dans les logs ;
- les liens de la sortie ne s'ouvrent que s'ils sont en `http` ou `https` ; un collage de plusieurs lignes demande une confirmation (option activée par défaut) ;
- `TerminalService.OpenPath` (chemin cliqué dans la sortie) exige une session ouverte et un chemin existant (`pathguard`) ; il n'exécute jamais rien : un fichier s'ouvre dans Visual Studio Code (`Code.exe`, jamais le script `code.cmd`, que `cmd.exe` interpréterait), sinon le fichier ou le dossier est montré dans l'Explorateur par l'API du shell (`SHOpenFolderAndSelectItems`).

### GitHub

- **Jeton** : il est gardé uniquement dans le coffre système (`github:<id du compte>`). Il n'apparaît ni en base, ni dans les logs, ni dans les événements, ni dans les DTO, ni dans l'interface ; des tests vérifient la base et les DTO. Le client Go l'injecte seulement dans l'en-tête `Authorization`, et les erreurs réseau sont réduites à leur nature.
- **Validation** : un jeton saisi est validé (`GET /user`) avant d'être enregistré. Un refus ne touche pas au compte déjà connecté.
- **Déconnexion** : elle supprime le jeton, le compte et le cache.
- **Entrées** : noms de propriétaires et de dépôts validés avant d'entrer dans une URL ; URL de clonage limitées à https, ssh et `utilisateur@hôte:chemin` (chemins locaux, `file:` et `ext::` refusés) ; alias SSH résolus par `ssh -G` (aucune connexion), nom d'alias validé.
- **Liens et images** : les liens vers github.com s'ouvrent après une confirmation qui montre l'adresse. La CSP autorise uniquement `https://avatars.githubusercontent.com` pour les images d'avatar.

### Opérations Git

Les chemins reçus de l'interface sont relatifs au dépôt (refus des chemins absolus et de `..`), passés après `--` ou par l'entrée standard avec `GIT_LITERAL_PATHSPECS=1`. Les noms de branches, de remotes et de références sont validés avant Git ; le message de commit passe par l'entrée standard. Les écritures d'un dépôt sont sérialisées. Les opérations destructrices (annulation des modifications, suppression d'une branche non fusionnée ou distante, push forcé, suppression d'un stash) demandent une confirmation qui en décrit les conséquences ; le push forcé n'existe qu'en `--force-with-lease` et exige de taper le nom de la branche. Les fichiers non suivis annulés vont à la corbeille ; une copie des fichiers suivis dont on annule les modifications est gardée dans `<données>/discarded/` (64 Mo au plus par annulation). La suppression d'une branche distante exige la saisie de son nom. Aucune demande d'identifiants dans un terminal invisible ; les identifiants écrits dans les URL sont masqués dans les messages et les logs. Les images d'un diff ne sont rendues qu'après reconnaissance de leur format (SVG exclu).

### Éditeurs

`ProjectsService.Open` et les chemins cliqués dans le terminal ne lancent qu'un éditeur détecté à son emplacement d'installation, ou la commande personnalisée des paramètres (chemin absolu d'un `.exe`), sur le dossier d'un projet connu ou un fichier existant. Les arguments sont séparés ; le chemin, nettoyé et absolu, ne peut pas être lu comme une option. `code.cmd` et tout fichier batch sont refusés.

### Programmes détachés

`Runner.Launch` démarre un programme qui doit survivre à NEXORA (un éditeur) : sans console, hors Job Object, sans attente. Il n'accepte que le chemin absolu d'un `.exe` existant ; les fichiers `.bat` et `.cmd` sont refusés, car Windows les exécute par `cmd.exe`, qui interpréterait leurs arguments. `ELECTRON_RUN_AS_NODE` est retiré de l'environnement transmis.

### Git et identifiants

Aucune commande Git ne peut attendre des identifiants : `GIT_TERMINAL_PROMPT=0`, `GIT_ASKPASS=""`, `SSH_ASKPASS=""` et `SSH_ASKPASS_REQUIRE=never` (un `GIT_ASKPASS` hérité, comme celui que VS Code définit dans ses terminaux, faisait attendre Git 88 s). Les identifiants ne viennent que du gestionnaire d'identifiants configuré (Git Credential Manager).

### Port de débogage

Le port de débogage de WebView2 (`NEXORA_REMOTE_DEBUGGING_PORT`) n'existe que dans les builds de développement (tag `dev`) ; un build de production ne l'ouvre jamais.

## Chemins

`internal/core/pathguard` valide tout chemin reçu de l'extérieur : chemin absolu obligatoire, refus des octets NUL, des espaces de noms de périphériques Windows (`\\.\`, `\\?\`), des noms réservés (`CON`, `NUL`, `COM1`…), des flux de données alternatifs NTFS et des noms finissant par un espace ou un point. `Guard.Resolve` résout les liens symboliques et les jonctions avant de vérifier que la cible reste dans une racine autorisée. Un test de fuzzing (`FuzzPathGuard`) vérifie qu'aucune entrée acceptée ne sort de la racine.

## Secrets

- Stockés uniquement dans le coffre du système (`internal/secrets`, Gestionnaire d'identifiants Windows) ; si le coffre est indisponible, l'opération échoue (`SECRET_STORE_UNAVAILABLE`) : jamais de repli en clair.
- La base, les événements, les DTO et les logs ne contiennent jamais de secret. Le type `secrets.Secret` s'affiche `***` dans toutes les sorties (texte, `%#v`, JSON, `slog`).
- Tous les logs passent par `secrets.RedactingHandler`, qui masque les tokens GitHub, les en-têtes `Authorization`, les jetons `Bearer`, les clés privées et les identifiants dans les URL, y compris dans les attributs imbriqués et les erreurs. Un test vérifie qu'aucun token d'un corpus d'exemples n'apparaît dans la sortie.

## Découverte des projets

- Lecture seule : aucun dossier parcouru n'est modifié ; seuls de petits fichiers de métadonnées (`HEAD`, `config` d'un dépôt, `package.json` jusqu'à 1 Mo) sont lus.
- Un fichier à la demande (OneDrive, attributs *recall*) n'est jamais ouvert : ses attributs sont lus dans la liste du dossier.
- Les liens symboliques et les jonctions ne sont pas suivis par défaut ; s'ils le sont, les boucles sont détectées.
- Accès refusé : compté et ignoré ; jamais d'élévation de privilèges.
- Les remotes sont enregistrés sans identifiants (`https://user:token@…` devient `https://…`) ; aucun programme n'est lancé (`git` n'est pas utilisé).
- Les chemins reçus du frontend (`AddRoot`, `AddProject`, `ExcludePath`, `TestExclusion`) passent par `pathguard.Clean`.
- Suppression d'un projet (`DeleteFromDisk`) : identifiant d'un projet connu uniquement, jamais un chemin libre ; envoi à la Corbeille (Windows demande avant toute suppression définitive) ; refus des disques entiers, du dossier utilisateur et de ses parents, des dossiers de NEXORA, des liens et jonctions, et d'un dossier trouvé par le scan qui n'est pas un dépôt Git ; confirmation par saisie du nom du projet dans l'interface.

### Travail en arrière-plan

- La vérification des projets, la surveillance (`fsnotify`) et le calcul du langage ne font que lire : noms de fichiers, petits fichiers de métadonnées (`HEAD`, `config`, `.gitmodules`, manifestes de 1 Mo au plus). L'échantillon du langage n'ouvre aucun fichier (pas de téléchargement de fichier à la demande).
- Les chemins lus dans `.gitmodules`, `go.work`, `Cargo.toml`, `pnpm-workspace.yaml`… sont confinés au projet (`..` et chemins absolus ignorés).
- Les règles d'exclusion de l'utilisateur sont validées (type, longueur, chemin absolu par `pathguard`, glob compilé) ; « Show again » n'accepte qu'une clé de chemin masqué existante.

## Base de données

- Sauvegardes : `BackupService` ne prend qu'un nom de fichier du dossier des sauvegardes (motif `nexora-<type>-<date>.db`, aucun séparateur), jamais un chemin. La restauration ne remplace la base qu'au démarrage suivant, base fermée, et garde la base remplacée dans le dossier des sauvegardes.
- Sauvegarde (`VACUUM INTO`) avant toute migration d'une base existante ; une base plus récente que l'application n'est jamais modifiée.
- Connexions de lecture en `query_only`.

## Content Security Policy

Injectée dans les builds de production (`frontend/vite.config.ts`) :

```
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:;
font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none';
frame-ancestors 'none'
```

Elle n'est pas appliquée par le serveur de développement Vite, qui injecte des scripts en ligne.

## Application Windows

- Manifest : `asInvoker` (jamais d'élévation), `longPathAware`, DPI `PerMonitorV2`.
- Instance unique : une seconde instance met la première au premier plan puis se ferme.
- Dossiers de données créés avec des droits réservés à l'utilisateur (`0700`).

## Configuration

- Le fichier `.env` n'est lu que par les builds de développement (tag `dev`). Les builds de release reçoivent leur configuration par `-ldflags -X` : version, commit, identifiant client GitHub (public).
- Aucune variable `VITE_*` ne doit contenir de secret : elles sont intégrées au JavaScript.

## Chaîne d'approvisionnement

- npm : `minimum-release-age=10080` (`frontend/.npmrc`) refuse toute version publiée depuis moins de 7 jours.
- Outils binaires (`sqlc`, `golangci-lint`) : versions épinglées, SHA-256 vérifié avant extraction (`scripts/tools`).
- CI : `gosec` (via golangci-lint), `govulncheck`, `go-licenses`, `pnpm audit`, analyse de secrets `gitleaks`, mises à jour Dependabot.

## Migration vers Rust

Mesures qui changent avec la version Rust (les autres sont reprises à l'identique) :

- **Plus de surface IPC** : sans WebView ni Wails, il n'y a ni méthode liée, ni JavaScript, ni stream à protéger. Le rapport de surface IPC disparaît. Les services valident toujours toutes leurs entrées.
- **`unsafe` confiné** à `nexora-platform` (appels Windows), chaque bloc justifié et testé ; `unsafe_code = "deny"` partout, seule la plateforme le lève (vérifié par `cargo xtask check-layers`).
- **Contenu affiché** : Markdown rendu sans HTML brut ; la Content Security Policy n'a plus d'objet.
- **Dépendances** : `cargo deny` (licences acceptées, failles RustSec, doublons) et `cargo audit` à la place de `govulncheck`, `gosec` et `pnpm audit`.
- **GPUI** (Apache-2.0) n'est pas en version 1.0 : sa version est figée dans `Cargo.lock` et chaque montée de version passe par `cargo deny` et les tests de l'interface.
- **Inchangé** : exécution sans shell, `pathguard`, secrets dans le coffre uniquement, consentement des commandes par empreinte, lecture seule de la découverte, confirmations des opérations destructrices, Git sans invite d'identifiants.

### Revue de la version Rust (R12, MIG-132)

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
