# Terminal intégré

Le prototype (Phase 07, jalon `PROTO`) fournit **un terminal** dans le panneau inférieur (`Ctrl+J`), ouvert dans le dossier personnel ou dans celui d'un projet. Les onglets, les splits, les profils, les terminaux multiples par projet et la restauration au démarrage arrivent avec le MVP.

Mesures de débit et de latence : [PERFORMANCE.md](./PERFORMANCE.md#1-terminal-r-01-r-14).

Décision technique : [ADR-0010](./adr/0010-pty-et-transport-du-terminal.md).

## Utilisation

- Le terminal démarre la première fois que le panneau inférieur s'ouvre, avec le shell par défaut : PowerShell 7 s'il est installé, sinon Windows PowerShell, sinon l'invite de commandes. Il s'ouvre dans le dossier personnel de l'utilisateur.
- **Dans un projet** : « Open in terminal » dans le menu d'un projet (vue *Projects*) ouvre le panneau inférieur et un terminal dans le dossier du projet, avec le shell du terminal en cours (ou le shell par défaut). Le nom du projet s'affiche dans la barre du terminal. Le terminal en cours est fermé : le prototype n'a qu'un terminal.
- La liste en haut du panneau choisit un autre shell ; « Restart » ferme le terminal en cours et en ouvre un nouveau avec ce shell, dans le même dossier.
- Fermer le panneau ne ferme pas le shell : sa sortie continue d'arriver et reste affichée à la réouverture. Après un rechargement de l'interface, le panneau se rattache au terminal ouvert (le contenu affiché avant le rechargement n'est pas conservé).
- Quand le shell se termine, son code de sortie s'affiche ; le terminal reste lisible jusqu'au redémarrage.
- Copier : `Ctrl+Shift+C` (ou la copie automatique de la sélection, si l'option est activée). Coller : `Ctrl+Shift+V`. Clic droit : copie la sélection, sinon colle (réglable).
- Coller plusieurs lignes demande une confirmation (option activée par défaut) : chaque ligne peut s'exécuter comme une commande.
- Les liens `http` et `https` de la sortie s'ouvrent dans le navigateur ; les autres schémas sont ignorés.
- Les **chemins de fichiers** de la sortie sont soulignés et cliquables : chemins absolus (`C:\code\app\main.go`) et relatifs avec un dossier et une extension (`src/app.ts`, `.\build.ps1`), suivis ou non d'une position (`main.go:12:5`, `Program.cs(7,13)`). Un chemin relatif est cherché dans le dossier où le terminal a démarré. Un clic ouvre le fichier dans Visual Studio Code à la ligne indiquée s'il est installé (`Code.exe` dans `%LOCALAPPDATA%\Programs\Microsoft VS Code` ou `%ProgramFiles%\Microsoft VS Code`), sinon le montre dans l'Explorateur ; un dossier est toujours montré dans l'Explorateur. Rien n'est jamais exécuté. Le choix de l'éditeur arrive avec PROJECT-007.
- Dans le terminal, seules la palette (`Ctrl+K`), l'aide des raccourcis (`Ctrl+/`) et le panneau inférieur (`Ctrl+J`) restent des raccourcis de l'application ; toutes les autres touches vont au shell.
- Les couleurs suivent le thème de l'interface (16 couleurs ANSI des tokens).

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
TerminalPanel (xterm.js) ──Start(shellId, projectId, cols, rows)──► TerminalService ─► terminal.Manager
        │                                                                       │
        └──── stream "terminal" ◄── trames binaires ──► Manager.Serve ◄──► Session ◄──► process.PTY (ConPTY + Job Object)
```

- **Pseudo-terminal** (`internal/process`, `StartPTY`) : programme résolu en chemin absolu, arguments séparés (aucun shell intermédiaire), dossier absolu, environnement hérité avec `TERM=xterm-256color` et `COLORTERM=truecolor`. Le programme démarre suspendu, entre dans un Job Object `KILL_ON_JOB_CLOSE`, puis reprend.
- **Session** (`internal/terminal`) : lit la sortie par blocs de 32 Ko. Une sortie interactive (touche renvoyée après une pause) part aussitôt. Une sortie qui coule en continu (bloc plein, ou trame précédente partie il y a moins de 20 ms) est regroupée : 8 ms ou 64 Ko au plus par trame. ConPTY écrit ligne par ligne : sans ce regroupement, chaque ligne coûterait une trame. Les trames attendent une connexion (après un rechargement, elles partent vers la nouvelle) ; au-delà de 1 Mo non acquitté par le frontend, la lecture s'arrête et le programme qui écrit attend.
- **Fermeture** : fermer la pseudo-console envoie `CTRL_CLOSE_EVENT` aux programmes du terminal ; ce qui tourne encore après 2 s est tué avec le Job Object. À la fermeture de NEXORA, tous les terminaux sont fermés ; si NEXORA plante, le système tue le Job Object.
- **Limite** : 50 terminaux ouverts au plus (`TERMINAL_LIMIT_REACHED`).

### Protocole du stream `terminal`

Chaque trame commence par un octet de type.

| Sens | Type | Contenu |
|---|---|---|
| Frontend → Go | `o` | Identifiant de la session ; obligatoirement la première trame |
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

Ils se règlent dans *Settings › Terminal* et s'appliquent sans redémarrer le terminal.

## Rendu

xterm.js 6 avec les addons `fit`, `web-links`, `search`, `unicode11` (largeur des emojis et caractères CJK) et `serialize`. Le rendu WebGL n'est actif que lorsque le panneau est visible ; il est libéré quand le panneau se ferme, et une perte du contexte WebGL ramène au rendu DOM.

## Mesurer

Les builds de développement (tag `dev`) ouvrent le port de débogage de WebView2 quand la variable `NEXORA_REMOTE_DEBUGGING_PORT` vaut un port entre 1024 et 65535 ; les builds de production ne l'ouvrent jamais. Un script peut alors piloter la fenêtre par le protocole Chrome DevTools (frappes, commandes) :

```powershell
go build -tags production,dev -o nexora-dev.exe ./cmd/nexora
$env:NEXORA_REMOTE_DEBUGGING_PORT = "9333"; .\nexora-dev.exe
```

- **Débit** : une commande se chronomètre dans le shell, par exemple `$s=[Diagnostics.Stopwatch]::StartNew(); cmd /c type gros.txt; $s.Elapsed`. Le contrôle de flux fait attendre le programme jusqu'à l'affichage : ce temps couvre toute la chaîne.
- **Latence** : avec `sessionStorage["nexora.terminalMetrics"] = "1"` (puis rechargement de la page), le terminal enregistre le temps entre chaque touche envoyée et la sortie suivante affichée (1 000 dernières valeurs), ainsi que le nombre de trames et d'octets reçus, dans `window.__nexoraTerminalMetrics`. Sans cette clé, rien n'est mesuré ni exposé.

Résultats : [PERFORMANCE.md](./PERFORMANCE.md#1-terminal-r-01-r-14).
