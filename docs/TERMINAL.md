# Terminal intégré

Le gestionnaire de terminaux ouvre **plusieurs terminaux**, en onglets et en splits, rattachés ou non à un projet. Ils s'affichent dans le panneau inférieur (`Ctrl+J`), dans la vue *Terminals* et dans l'onglet *Terminals* d'un projet. Les profils, les commandes enregistrées (lancées seulement après consentement) et la restauration au démarrage complètent l'ensemble.

Mesures de débit et de latence : [PERFORMANCE.md](./PERFORMANCE.md).

Décision technique : [ADR-0010](./adr/0010-pty-et-transport-du-terminal.md).

## Utilisation

### Terminaux, onglets et splits

- Le premier terminal démarre quand le panneau inférieur s'ouvre et qu'aucun terminal n'existe, avec le shell par défaut (`terminal.defaultShell` ; vide : PowerShell 7 s'il est installé, sinon Windows PowerShell, sinon l'invite de commandes), dans le dossier personnel.
- **Nouveau terminal** : `Ctrl+Shift+T`, la commande de la palette ou le bouton `+` de la barre des onglets, dont le menu propose aussi les autres shells et les profils.
- **Onglets** : un clic sélectionne, un double-clic renomme (80 caractères), le clic du milieu ou `Suppr` ferme, le glisser-déposer réordonne. Le menu contextuel duplique (même shell, profil, projet et dossier), divise à droite ou en bas, exporte le contenu (historique compris) en texte ou en page HTML avec les couleurs, ferme. Indicateurs : point animé quand un programme tourne (son nom en info-bulle), code de sortie (vert pour 0, rouge sinon), point bleu quand un onglet en arrière-plan a reçu de la sortie.
- **Splits** : « Split right » et « Split down » ouvrent un terminal à côté du terminal actif (même shell, projet et profil) ; les splits s'imbriquent et se redimensionnent à la souris. `Alt+flèches` passe au volet voisin, `Ctrl+Shift+Entrée` agrandit le volet actif ou restaure les volets, `Ctrl+Shift+W` ferme le terminal actif. `Ctrl+Tab` et `Ctrl+Shift+Tab` passent d'un onglet à l'autre.
- **Emplacements** : les mêmes terminaux s'affichent dans le panneau inférieur, la vue *Terminals* (avec la liste de tous les terminaux regroupés par projet, une recherche par nom ou dossier, leur état et la bascule d'un clic) et l'onglet *Terminals* d'un projet (seulement les terminaux de ce projet). Un terminal ne s'affiche qu'à un endroit à la fois : la dernière surface ouverte les montre, les autres proposent « Show them here ».
- **Fermer** un terminal dont un programme tourne (`node`, `go`…) demande une confirmation. Fermer NEXORA alors qu'un terminal exécute un programme suspend la fermeture et affiche le nombre de terminaux concernés ; « Quit » ferme l'application et tous ses terminaux.
- Fermer le panneau ou changer de vue ne ferme aucun shell : leur sortie continue d'arriver. L'historique de chaque terminal est gardé dans la limite du réglage `terminal.scrollbackMB`.
- Quand le shell se termine, son code de sortie s'affiche ; « Restart » ouvre un nouveau terminal à la même place (même shell, profil, projet et titre).
- **Recherche dans la sortie** : `Ctrl+F` ou la loupe ; `Entrée` et `Maj+Entrée` passent aux occurrences suivante et précédente ; options de casse et d'expression régulière ; `Échap` ferme.
- **Dans un projet** : « Open in terminal » dans le menu d'un projet (vue *Projects*, ou `Ctrl+`` `) ouvre le panneau inférieur et un nouveau terminal dans le dossier du projet.
- **Dans sa fenêtre** : « Move to a new window » dans le menu d'un onglet. Fermer cette fenêtre, ou « Put back in the main window », remet l'onglet dans la fenêtre principale sans arrêter ses programmes ; au démarrage suivant, il est restauré dans la fenêtre principale.
- Sélection à la souris (mot au double-clic, ligne au triple-clic, extension avec `Maj`). Copier : `Ctrl+Shift+C`, ou `Ctrl+C` avec une sélection (ou la copie automatique de la sélection, si l'option est activée). Coller : `Ctrl+V` ou `Maj+Inser`. Clic droit : copie la sélection, sinon colle (réglable).
- Coller plusieurs lignes demande une confirmation (option activée par défaut) : chaque ligne peut s'exécuter comme une commande.
- `Ctrl`+survol souligne les liens et les chemins ; `Ctrl`+clic ouvre un lien `http` ou `https` dans le navigateur ; les autres schémas sont ignorés.
- Les **chemins de fichiers** de la sortie s'ouvrent de la même façon : chemins absolus (`C:\code\app\main.go`) et relatifs avec un dossier et une extension (`src/app.ts`, `.\build.ps1`), suivis ou non d'une position (`main.go:12:5`, `Program.cs(7,13)`). Un chemin relatif est cherché dans le dossier où le terminal a démarré (ou dans le dossier courant avec l’intégration du shell). `Ctrl`+clic ouvre un fichier d'un projet dans son onglet *Éditeur* à la ligne indiquée, et montre les autres dans l'Explorateur ; un dossier est toujours montré dans l'Explorateur. Rien n'est jamais exécuté.
- Dans un terminal, seuls la palette (`Ctrl+K`), l'aide des raccourcis (`Ctrl+/`), le panneau inférieur (`Ctrl+J`) et les raccourcis des terminaux ci-dessus restent des raccourcis de l'application, ainsi que le zoom (`Ctrl++`, `Ctrl+-`, `Ctrl+0`) ; toutes les autres touches vont au shell.
- La molette défile au pixel, d'un mouvement continu. Une sortie continue est dessinée à intervalles d'au moins 8 ms ; l'écho d'une frappe s'affiche aussitôt.
- Changer de projet, de page ou revenir à la vue globale n'arrête aucun terminal. Fermer la fenêtre principale avec des terminaux ouverts demande une confirmation.
- Les couleurs suivent le thème de l'interface (16 couleurs ANSI du thème, 256 couleurs et truecolor).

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

La disposition (onglets, splits, terminal actif) et les terminaux sont enregistrés une seconde après chaque changement ; leur sortie (500 000 octets au plus chacun) toutes les 60 s et à la fermeture. Au lancement suivant, chaque terminal est rouvert avec un **nouveau processus**, le même shell, profil, projet, titre et dossier (dossier du projet si l'ancien a disparu), et son ancienne sortie réaffichée sous la mention « restored output ». Aucune commande n'est relancée : un terminal ouvert par une commande n'est pas restauré, et les commandes de démarrage approuvées ne sont saisies que si `terminal.runStartupOnRestore` est activé. La restauration et le réaffichage du contenu se désactivent dans *Settings › Terminal*.

### Intégration du shell (expérimentale)

Désactivée par défaut ; *Settings › Terminal › Shell integration* (`terminal.shellIntegration`) l’active pour les terminaux ouverts ensuite. Le shell signale alors le début et la fin de chaque commande, son code de sortie et son dossier :

- **Marques** : un point vert devant une commande réussie, une croix rouge devant une commande échouée, un point gris pendant qu’elle tourne ; l’info-bulle donne la commande, son code et sa durée.
- **Navigation** : `Ctrl+Shift+Haut` et `Ctrl+Shift+Bas` ; le bouton de la barre des onglets liste les 20 dernières commandes, un clic montre leur sortie. 500 commandes sont gardées par terminal, en mémoire seulement.
- **Dossier courant** : un split, une copie, la restauration et les chemins relatifs cliqués partent du dossier où se trouve le shell. Un chemin réseau annoncé par la sortie est ignoré.
- **Commande longue** : une commande de plus de 30 s qui se termine alors que son terminal n’est pas affiché, ou que NEXORA n’est pas la fenêtre active, est annoncée. La notification nomme le programme, jamais ses arguments.

| Shell | Mise en place |
|---|---|
| PowerShell 7 et 5.1 | Automatique : le script est passé avec `-NoExit -Command`, après le profil de l’utilisateur ; aucune politique d’exécution n’est changée |
| Git Bash | Automatique : `--init-file` avec `shell\nexora.bash` du dossier de données, qui lit d’abord `/etc/profile` et le profil de l’utilisateur |
| bash et zsh sous WSL | À la main : `source` de `nexora.bash` ou `nexora.zsh` (dossier `shell` des données, écrit à l’ouverture d’un terminal quand l’option est active) à la fin de `~/.bashrc` ou `~/.zshrc`. Le dossier Linux n’est pas suivi |
| Invite de commandes, shell personnalisé | Pas d’intégration |

Un profil qui donne ses propres arguments démarre sans intégration. Aucun fichier de l’utilisateur n’est modifié. Les marques des lignes affichées peuvent disparaître quand la largeur du terminal change.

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
vues (panneau, vue Terminals, onglet d'un projet) ─► nexora-terminal::Manager ─► nexora-process (ConPTY + Job Object)
Session : thread de lecture ─► alacritty_terminal (grille) + tampon circulaire ─► vue GPUI réveillée une fois jusqu'à son prochain dessin
Store ─► SQLite (profils, commandes, historique, disposition, contenu à restaurer)
```

- **Pseudo-terminal** (`nexora-process`) : programme résolu en chemin absolu, arguments séparés (aucun shell intermédiaire), dossier absolu passé par `pathguard`, environnement hérité avec `TERM=xterm-256color` et `COLORTERM=truecolor`. Le programme démarre suspendu, entre dans un Job Object `KILL_ON_JOB_CLOSE`, puis reprend.
- **Session** (`nexora-terminal`) : un thread lit la sortie et l'analyse dans la grille d'`alacritty_terminal` ; l'interface est réveillée une fois jusqu'à son prochain dessin. Contrôle de flux par contre-pression : quand l'interface est en retard, la lecture attend et le programme qui écrit ralentit. Les réponses du terminal (position du curseur…) sont renvoyées au shell ; le presse-papiers n'est jamais lu ni écrit par un programme.
- **Fermeture** : fermer la pseudo-console envoie `CTRL_CLOSE_EVENT` aux programmes du terminal ; ce qui tourne encore après 2 s est tué avec le Job Object. À la fermeture de NEXORA, tous les terminaux sont fermés ; si NEXORA plante, le système tue le Job Object.
- **Limite** : 50 terminaux ouverts au plus par défaut, réglable de 1 à 100 (`TERMINAL_LIMIT_REACHED`).
- **Tampon** : chaque session garde sa sortie dans un anneau (`terminal.scrollbackMB`, 1 à 16 Mo, alloué au fil de la sortie), source du contenu enregistré pour la restauration.
- **Programme actif** : les processus descendants du shell sont lus 400 ms après une sortie (jamais en continu) ; le nom affiché est celui du descendant le plus récent : il est approximatif.
- **Fermeture de la fenêtre** : si un terminal exécute un programme, une confirmation (« Quitter NEXORA ? ») indique le nombre de terminaux concernés.

La sortie n'est jamais écrite dans les logs ; seuls le démarrage (type de shell) et la fin (code de sortie) d'un terminal le sont.

## Paramètres

| Clé | Type | Défaut |
|---|---|---|
| `terminal.customShellPath` · `terminal.customShellArgs` | Texte | vide |
| `terminal.fontFamily` | Texte (nom de police ; vide : police de l'interface) | vide |
| `terminal.fontSize` | Entier, 8 à 32 | `13` |
| `terminal.lineHeight` | Entier, 100 à 200 (% de la taille) | `120` |
| `terminal.cursorStyle` | `block`, `bar`, `underline` | `block` |
| `terminal.cursorBlink` | Booléen | `true` |
| `terminal.copyOnSelect` | Booléen | `false` |
| `terminal.rightClick` | `copyPaste`, `paste`, `none` | `copyPaste` |
| `terminal.warnMultilinePaste` | Booléen | `true` |
| `terminal.shellIntegration` | Booléen (expérimental) | `false` |
| `terminal.defaultShell` | Identifiant d'un shell détecté ; vide : automatique | vide |
| `terminal.maxSessions` | Entier, 1 à 100 | `50` |
| `terminal.scrollbackMB` | Entier, 1 à 16 | `2` |
| `terminal.restore` · `terminal.restoreContent` | Booléen | `true` · `true` |
| `terminal.runStartupOnRestore` | Booléen | `false` |

Ils se règlent dans *Settings › Terminal* (avec un bouton pour détecter à nouveau les shells) et s'appliquent sans redémarrer les terminaux ; la taille du tampon vaut pour les terminaux ouverts ensuite.

## Rendu

Grille dessinée par GPUI : une ligne de texte coloré par rangée, vue mise en cache et redessinée seulement quand la sortie change. Gras, italique, souligné, barré, inversé, atténué, caractères larges ; curseur bloc, barre ou souligné (réglage, ou forme demandée par le programme), clignotant sauf réglage ou mouvements réduits. Le terminal est annoncé « Terminal <titre> » aux lecteurs d'écran.

## Mesurer

Avec `NEXORA_TERMINAL_METRICS=1`, chaque terminal mesure le temps entre une touche envoyée au shell et l'image suivante qui montre sa sortie (une touche sans écho pendant 2 s n'est pas comptée) et journalise la médiane, le 95e centile et le maximum toutes les 100 touches. Sans la variable, rien n'est mesuré.

Résultats : [PERFORMANCE.md](./PERFORMANCE.md).
