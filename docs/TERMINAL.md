# Terminal intégré

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md), interface avec GPUI : [ADR-0012](./adr/0012-interface-gpui.md)) : ce document décrit la version actuelle (Go, Wails, React). La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

Le gestionnaire de terminaux (Phase 07, jalon `MVP`) ouvre **plusieurs terminaux**, en onglets et en splits, rattachés ou non à un projet. Ils s'affichent dans le panneau inférieur (`Ctrl+J`), dans la vue *Terminals* et dans l'onglet *Terminals* d'un projet. Les profils, les commandes enregistrées (lancées seulement après consentement) et la restauration au démarrage complètent l'ensemble.

Mesures de débit et de latence : [PERFORMANCE.md](./PERFORMANCE.md#1-terminal-r-01-r-14).

Décision technique : [ADR-0010](./adr/0010-pty-et-transport-du-terminal.md).

## Utilisation

### Terminaux, onglets et splits

- Le premier terminal démarre quand le panneau inférieur s'ouvre et qu'aucun terminal n'existe, avec le shell par défaut (`terminal.defaultShell` ; vide : PowerShell 7 s'il est installé, sinon Windows PowerShell, sinon l'invite de commandes), dans le dossier personnel.
- **Nouveau terminal** : `Ctrl+Shift+T`, la commande de la palette ou le bouton `+` de la barre des onglets, dont le menu propose aussi les autres shells et les profils.
- **Onglets** : un clic sélectionne, un double-clic renomme (80 caractères), le clic du milieu ou `Suppr` ferme, le glisser-déposer réordonne. Le menu contextuel duplique (même shell, profil, projet et dossier), divise à droite ou en bas, ferme. Indicateurs : point animé quand un programme tourne (son nom en info-bulle), code de sortie (vert pour 0, rouge sinon), point bleu quand un onglet en arrière-plan a reçu de la sortie.
- **Splits** : « Split right » et « Split down » ouvrent un terminal à côté du terminal actif (même shell, projet et profil) ; les splits s'imbriquent et se redimensionnent à la souris. `Alt+flèches` passe au volet voisin, `Ctrl+Shift+Entrée` agrandit le volet actif ou restaure les volets, `Ctrl+Shift+W` ferme le terminal actif. `Ctrl+Tab` et `Ctrl+Shift+Tab` passent d'un onglet à l'autre.
- **Emplacements** : les mêmes terminaux s'affichent dans le panneau inférieur, la vue *Terminals* (avec la liste de tous les terminaux regroupés par projet, une recherche par nom ou dossier, leur état et la bascule d'un clic) et l'onglet *Terminals* d'un projet (seulement les terminaux de ce projet). Un terminal ne s'affiche qu'à un endroit à la fois : la dernière surface ouverte les montre, les autres proposent « Show them here ».
- **Fermer** un terminal dont un programme tourne (`node`, `go`…) demande une confirmation. Fermer NEXORA alors qu'un terminal exécute un programme suspend la fermeture et affiche le nombre de terminaux concernés ; « Quit » ferme l'application et tous ses terminaux.
- Fermer le panneau ou changer de vue ne ferme aucun shell : leur sortie continue d'arriver. Après un rechargement de l'interface, chaque terminal se rattache à son shell et **rejoue sa sortie récente** (tampon de 2 Mo par terminal, réglable).
- Quand le shell se termine, son code de sortie s'affiche ; « Restart » ouvre un nouveau terminal à la même place (même shell, profil, projet et titre).
- **Recherche dans la sortie** : `Ctrl+F` ou la loupe ; `Entrée` et `Maj+Entrée` passent aux occurrences suivante et précédente ; options de casse et d'expression régulière ; `Échap` ferme.
- **Dans un projet** : « Open in terminal » dans le menu d'un projet (vue *Projects*, ou `Ctrl+`` `) ouvre le panneau inférieur et un nouveau terminal dans le dossier du projet.
- Copier : `Ctrl+Shift+C` (ou la copie automatique de la sélection, si l'option est activée). Coller : `Ctrl+Shift+V`. Clic droit : copie la sélection, sinon colle (réglable).
- Coller plusieurs lignes demande une confirmation (option activée par défaut) : chaque ligne peut s'exécuter comme une commande.
- Les liens `http` et `https` de la sortie s'ouvrent dans le navigateur ; les autres schémas sont ignorés.
- Les **chemins de fichiers** de la sortie sont soulignés et cliquables : chemins absolus (`C:\code\app\main.go`) et relatifs avec un dossier et une extension (`src/app.ts`, `.\build.ps1`), suivis ou non d'une position (`main.go:12:5`, `Program.cs(7,13)`). Un chemin relatif est cherché dans le dossier où le terminal a démarré. Un clic ouvre le fichier dans Visual Studio Code à la ligne indiquée s'il est installé, sinon le montre dans l'Explorateur ; un dossier est toujours montré dans l'Explorateur. Rien n'est jamais exécuté.
- Dans un terminal, seuls la palette (`Ctrl+K`), l'aide des raccourcis (`Ctrl+/`), le panneau inférieur (`Ctrl+J`) et les raccourcis des terminaux ci-dessus restent des raccourcis de l'application ; toutes les autres touches vont au shell.
- Les couleurs suivent le thème de l'interface (16 couleurs ANSI des tokens).

### Profils

Un profil décrit un terminal type : nom, type (général, frontend, backend, tests, Git, personnalisé), shell (ou le shell par défaut), arguments ajoutés à ceux du shell, dossier (dossier du projet, sous-dossier du projet, autre dossier, dossier personnel), variables d'environnement (une par ligne, `NOM=valeur` ; aucun secret), commande de démarrage. Il est global ou propre à un projet. Les profils se gèrent dans l'onglet *Terminals* d'un projet, section *Profiles* : création, modification, duplication, suppression, ordre (flèches). Les profils globaux y apparaissent aussi.

- Un sous-dossier est relatif au dossier du projet et vérifié par `pathguard` (aucune sortie du projet) ; un sous-dossier absent ou un projet disparu est refusé.
- La **commande de démarrage** n'est saisie à l'ouverture qu'après approbation (bouton « Approve », qui montre la commande exacte). L'empreinte SHA-256 du texte approuvé est enregistrée : modifier la commande retire l'approbation.
- **Profils suggérés** : d'après les fichiers du projet, à la racine et dans les sous-dossiers usuels (`web`, `frontend`, `client`, `app`, `ui`, `backend`, `server`, `api`) : *Frontend (dossier)* là où se trouve un `package.json`, *Backend (dossier)* là où se trouve un `go.mod`, un `Cargo.toml` ou un `pyproject.toml`, puis *Tests* (s'il y a eu une suggestion) et *Git*, dans le dossier du projet. Ce sont des propositions : un clic les ajoute, sans commande de démarrage, et rien ne s'exécute.

### Commandes enregistrées et consentement

- Section *Commands* de l'onglet *Terminals* d'un projet : nom, commande, sous-dossier, profil, favori, bouton de lancement ; commandes du projet et commandes globales.
- **Commandes détectées** : scripts de `package.json` (avec le gestionnaire du projet : pnpm, yarn, bun ou npm selon le fichier de verrouillage, celui de la racine pour un sous-dossier qui n'en a pas), `go run .` et `go test ./...`, `cargo run` et `cargo test`, `docker compose up`, tâches de `Taskfile.yml`, cibles de `Makefile`, à la racine et dans les sous-dossiers usuels. Elles peuvent être lancées ou enregistrées.
- **Consentement** : une commande n'est jamais exécutée sans clic. À la première exécution d'une commande enregistrée, un dialogue montre la commande exacte, le dossier et le shell : « Run » ou « Run and don't ask again ». La seconde option enregistre l'empreinte SHA-256 du texte ; modifier la commande redemande l'accord. Une commande détectée demande l'accord à chaque fois. Le backend refuse toute exécution sans accord (`TERMINAL_CONSENT_REQUIRED`).
- **Lancement** : boutons de lancement dans l'*Overview* et l'onglet *Terminals* du projet, commandes « Run: … » de la palette (projet affiché). Par défaut, un nouveau terminal nommé d'après la commande ; le dialogue de consentement propose aussi le terminal actif.
- Dans un nouveau terminal PowerShell (7 ou 5.1) ou Git Bash, la commande est le programme du shell (`-Command`, `-c`) : le terminal se termine avec elle et son **code de sortie** est enregistré. Avec un autre shell, ou dans le terminal actif, la commande est saisie dans le shell et son code de sortie reste inconnu.
- **Historique** : les commandes lancées par l'application (pas celles tapées à la main) avec leur date et leur code de sortie quand il est connu ; 1 000 gardées.

### Restauration au démarrage

La disposition (onglets, splits, terminal actif) et les terminaux sont enregistrés une seconde après chaque changement ; leur sortie (2 000 dernières lignes, 500 Ko au plus) toutes les 60 s et quand la fenêtre passe en arrière-plan. Au lancement suivant, chaque terminal est rouvert avec un **nouveau processus**, le même shell, profil, projet, titre et dossier (dossier du projet si l'ancien a disparu), et son ancienne sortie réaffichée sous la mention « restored output ». Aucune commande n'est relancée : un terminal ouvert par une commande n'est pas restauré, et les commandes de démarrage approuvées ne sont saisies que si `terminal.runStartupOnRestore` est activé. La restauration et le réaffichage du contenu se désactivent dans *Settings › Terminal*.

## Shells détectés

| Shell | Recherche | Arguments |
|---|---|---|
| PowerShell 7 | `%ProgramFiles%\PowerShell\7\pwsh.exe`, puis le `PATH`, puis l'alias du Microsoft Store ; version lue dans l'exécutable (ou dans le dossier du paquet du Store) | `-NoLogo` |
| Windows PowerShell 5.1 | `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe` | `-NoLogo` |
| Invite de commandes | `%ComSpec%`, sinon `System32\cmd.exe` | — |
| Git Bash | Dossier d'installation lu dans le registre (`HKLM` puis `HKCU\SOFTWARE\GitForWindows\InstallPath`), sinon `%ProgramFiles%\Git` ; `bin\bash.exe` | `--login -i` |
| WSL | Une entrée par distribution de `wsl.exe -l -q` (sortie UTF-16 ; distributions internes de Docker Desktop exclues) | `-d <distribution> --cd <dossier>` |
| Shell personnalisé | Paramètres `terminal.customShellPath` (chemin absolu d'un `.exe` ou `.com` existant) et `terminal.customShellArgs` (syntaxe de ligne de commande Windows) | Ceux du paramètre |

Un shell personnalisé invalide est listé avec un code d'erreur (`PATH_INVALID`, `PATH_NOT_FOUND`, `INVALID_ARGUMENT`) affiché dans les paramètres, et n'est jamais lancé. La détection est relancée à chaque appel de `TerminalService.Shells`.

## Fonctionnement

```
TerminalManager (xterm.js) ──Open(req) · RunCommand(req) · Restore(saved)──► TerminalService ─► terminal.Manager
        │                                                                       │
        └──── stream "terminal" ◄── trames binaires ──► Manager.Serve ◄──► Session ◄──► process.PTY (ConPTY + Job Object)
```

- **Pseudo-terminal** (`internal/process`, `StartPTY`) : programme résolu en chemin absolu, arguments séparés (aucun shell intermédiaire), dossier absolu, environnement hérité avec `TERM=xterm-256color` et `COLORTERM=truecolor`. Le programme démarre suspendu, entre dans un Job Object `KILL_ON_JOB_CLOSE`, puis reprend.
- **Session** (`internal/terminal`) : lit la sortie par blocs de 32 Ko. Une sortie interactive (touche renvoyée après une pause) part aussitôt. Une sortie qui coule en continu (bloc plein, ou trame précédente partie il y a moins de 20 ms) est regroupée : 8 ms ou 64 Ko au plus par trame. ConPTY écrit ligne par ligne : sans ce regroupement, chaque ligne coûterait une trame. Les trames attendent une connexion (après un rechargement, elles partent vers la nouvelle) ; au-delà de 1 Mo non acquitté par le frontend, la lecture s'arrête et le programme qui écrit attend.
- **Fermeture** : fermer la pseudo-console envoie `CTRL_CLOSE_EVENT` aux programmes du terminal ; ce qui tourne encore après 2 s est tué avec le Job Object. À la fermeture de NEXORA, tous les terminaux sont fermés ; si NEXORA plante, le système tue le Job Object.
- **Limite** : 50 terminaux ouverts au plus par défaut, réglable de 1 à 100 (`TERMINAL_LIMIT_REACHED`).
- **Tampon de défilement** : chaque session garde sa dernière sortie envoyée dans un anneau de 2 Mo (1 à 16 Mo, `terminal.scrollbackMB`). Une vue qui s'ouvre par la trame `r` reçoit d'abord ce tampon, puis la suite.
- **Programme actif** : `process.Descendants` lit les processus descendants du shell (instantané Toolhelp32, sans `conhost.exe`) ; le frontend interroge `Activity` toutes les 2 s quand un terminal est affiché. Le nom affiché est celui du descendant le plus récent : il est approximatif.
- **Fermeture de la fenêtre** : si un terminal exécute un programme, la fermeture est annulée et l'événement `terminal.closeRequested` demande une confirmation ; `ConfirmClose` ferme alors l'application.

### Protocole du stream `terminal`

Chaque trame commence par un octet de type.

| Sens | Type | Contenu |
|---|---|---|
| Frontend → Go | `o` | Identifiant de la session ; obligatoirement la première trame |
| Frontend → Go | `r` | Comme `o`, mais le tampon de défilement est d'abord renvoyé (rattachement après un rechargement) |
| Frontend → Go | `i` | Saisie clavier, écrite telle quelle dans le terminal |
| Frontend → Go | `a` | Nombre d'octets affichés (`uint32`, little endian) |
| Go → frontend | `d` | Sortie du terminal (séquences VT, UTF-8 ; un caractère peut être coupé entre deux trames) |
| Go → frontend | `x` | Code de sortie du shell (`int32`, little endian) ; renvoyé à toute connexion ouverte après la fin |
| Go → frontend | `g` | Session inconnue ou fermée ; la connexion se ferme |

La sortie n'est jamais écrite dans les logs ; seuls le démarrage (type de shell) et la fin (code de sortie) d'un terminal le sont.

## Paramètres

| Clé | Type | Défaut |
|---|---|---|
| `terminal.customShellPath` · `terminal.customShellArgs` | Texte | vide |
| `terminal.fontFamily` | Texte (police CSS ; vide : police de l'interface) | vide |
| `terminal.fontSize` | Entier, 8 à 32 | `13` |
| `terminal.lineHeight` | Entier, 100 à 200 (% de la taille) | `120` |
| `terminal.cursorStyle` | `block`, `bar`, `underline` | `block` |
| `terminal.cursorBlink` | Booléen | `true` |
| `terminal.copyOnSelect` | Booléen | `false` |
| `terminal.rightClick` | `copyPaste`, `paste`, `none` | `copyPaste` |
| `terminal.warnMultilinePaste` | Booléen | `true` |
| `terminal.defaultShell` | Identifiant d'un shell détecté ; vide : automatique | vide |
| `terminal.maxSessions` | Entier, 1 à 100 | `50` |
| `terminal.scrollbackMB` | Entier, 1 à 16 | `2` |
| `terminal.restore` · `terminal.restoreContent` | Booléen | `true` · `true` |
| `terminal.runStartupOnRestore` | Booléen | `false` |

Ils se règlent dans *Settings › Terminal* (avec un bouton pour détecter à nouveau les shells) et s'appliquent sans redémarrer les terminaux ; la taille du tampon vaut pour les terminaux ouverts ensuite.

## Rendu

xterm.js 6 avec les addons `fit`, `web-links`, `search`, `unicode11` (largeur des emojis et caractères CJK) et `serialize`. Chaque terminal a sa propre instance xterm.js, conservée hors des composants. Le rendu WebGL n'est actif que pour les terminaux visibles ; il est libéré quand un terminal est masqué, et une perte du contexte WebGL ramène au rendu DOM.

## Mesurer

Les builds de développement (tag `dev`) ouvrent le port de débogage de WebView2 quand la variable `NEXORA_REMOTE_DEBUGGING_PORT` vaut un port entre 1024 et 65535 ; les builds de production ne l'ouvrent jamais. Un script peut alors piloter la fenêtre par le protocole Chrome DevTools (frappes, commandes) :

```powershell
go build -tags production,dev -o nexora-dev.exe ./cmd/nexora
$env:NEXORA_REMOTE_DEBUGGING_PORT = "9333"; .\nexora-dev.exe
```

- **Débit** : une commande se chronomètre dans le shell, par exemple `$s=[Diagnostics.Stopwatch]::StartNew(); cmd /c type gros.txt; $s.Elapsed`. Le contrôle de flux fait attendre le programme jusqu'à l'affichage : ce temps couvre toute la chaîne.
- **Latence** : avec `sessionStorage["nexora.terminalMetrics"] = "1"` (puis rechargement de la page), le dernier terminal ouvert enregistre le temps entre chaque touche envoyée et la sortie suivante affichée (1 000 dernières valeurs), ainsi que le nombre de trames et d'octets reçus, dans `window.__nexoraTerminalMetrics`. Sans cette clé, rien n'est mesuré ni exposé.

Version Rust : avec `NEXORA_TERMINAL_METRICS=1`, chaque terminal mesure le temps entre une touche envoyée au shell et l'image suivante qui montre sa sortie (une touche sans écho pendant 2 s n'est pas comptée) et journalise toutes les 100 touches la médiane, le 95e centile et le maximum (`terminal key latency`). Sans la variable, rien n'est mesuré.

Résultats : [PERFORMANCE.md](./PERFORMANCE.md#1-terminal-r-01-r-14).

## Migration vers Rust

- **Émulation** : `alacritty_terminal` (grille VT, couleurs, sélection, recherche) remplace xterm.js ; la grille est dessinée par GPUI, sur le modèle du terminal de Zed.
- **Pseudo-terminal** : ConPTY direct et Job Object, portés de `internal/process` vers `nexora-process` ([ADR-0010](./adr/0010-pty-et-transport-du-terminal.md) pour la partie ConPTY).
- **Transport** : le stream Wails et ses trames disparaissent ; la sortie passe par un canal interne borné, avec le même contrôle de flux et le même tampon circulaire rejoué.
- **Inchangé** : shells détectés, profils, commandes enregistrées et consentement, restauration, raccourcis, paramètres `terminal.*`, tables de la base.
- **Objectif** : latence de frappe inférieure à 8 ms, sans WebView entre le clavier et l'écran.
