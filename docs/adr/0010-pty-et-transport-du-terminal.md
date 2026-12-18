# ADR-0010 : Pseudo-terminal ConPTY direct et transport par stream Wails

- **Statut** : Remplacé en partie par [ADR-0011](./0011-migration-rust-skia.md) : ConPTY direct conservé (`nexora-process`), transport par stream Wails remplacé par un canal interne ; version Go retirée le 2026-12-18 (MIG-141)
- **Date** : 2026-12-16
- **Tâche** : TERMINAL-001, TERMINAL-003

## Contexte

Le terminal intégré lance un shell (PowerShell, CMD, Git Bash, WSL…) dans un pseudo-terminal et affiche sa sortie avec xterm.js. Il faut :

- un pseudo-terminal Windows (ConPTY, Windows 10 1809 et plus) redimensionnable, sans CGO ;
- que le shell et tous ses descendants meurent avec le terminal ou avec NEXORA, même en cas de plantage ;
- respecter la règle du projet : tout processus est lancé par `internal/process` ;
- transporter un flux continu, parfois massif (une compilation verbeuse, `cat` d'un gros fichier), dans l'ordre, sans saturer la mémoire ni figer l'interface ;
- ne pas ouvrir de port réseau local.

## Options envisagées

Pseudo-terminal :

1. **`aymanbagabas/go-pty`** (MIT) : multiplateforme ; ajoute une dépendance et cache le lancement du processus, ce qui empêche de le placer dans un Job Object avant qu'il s'exécute.
2. **`UserExistsError/conpty`** + **`creack/pty`** (MIT) : deux dépendances, même limite sur le Job Object.
3. **ConPTY direct par `golang.org/x/sys/windows`** (BSD-3, déjà présent) : `CreatePseudoConsole`, `ResizePseudoConsole`, `ClosePseudoConsole` et `CreateProcess` avec `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`. Environ 200 lignes à maintenir.

Transport :

1. **Événements Wails** (`terminal:<id>:data`) : passent par `evaluateJavaScript`, imposent du texte (base64 ou UTF-8 coupé entre deux lots) et n'ont pas de contre-pression.
2. **Serveur WebSocket sur `127.0.0.1`** : port local joignable par les autres processus de la machine, jeton et vérification d'origine à gérer.
3. **Streams Wails 3.1** (`App.HandleStream`) : trames binaires dans les deux sens, ordonnées, portées par le serveur d'assets de la fenêtre (même origine, aucun port), tampons bornés et `Send` bloquant quand la fenêtre est en retard.

## Décision

ConPTY est appelé directement depuis `internal/process` (`process.StartPTY`), et les flux passent par un stream Wails nommé `terminal`.

- Le programme démarre suspendu, entre dans un Job Object `KILL_ON_JOB_CLOSE`, puis reprend : aucun de ses descendants ne peut s'en échapper, et la fermeture du dernier handle (fin normale ou plantage de NEXORA) les tue tous.
- Les trames sont binaires : la sortie arrive en octets bruts et xterm.js décode l'UTF-8 lui-même, y compris un caractère coupé entre deux trames. Aucun base64.
- Le contrôle de flux repose sur des accusés de réception : le frontend acquitte les octets affichés par xterm.js, et la lecture du pseudo-terminal s'arrête au-delà de 1 Mo non acquitté. Le programme qui écrit attend alors, comme dans un terminal natif.
- Le repli WebSocket (ADR-0011 prévu par la roadmap) n'est pas nécessaire : les streams n'ouvrent aucun port. Il n'est pas implémenté.

## Conséquences

- Aucune dépendance Go ajoutée ; le code ConPTY est testé sur Windows (sortie, entrée, code de sortie, redimensionnement, arbre de processus tué, débit).
- Mesures (machine de développement, [PERFORMANCE.md](../PERFORMANCE.md#1-terminal-r-01-r-14)) : environ 29 Mo/s à travers ConPTY pour un programme qui écrit par gros blocs ; de bout en bout dans l'application, 50 Mo en 29,8 s (1,7 Mo/s) avec `cmd /c type`, pour un plafond de ConPTY seul de 2,2 Mo/s ; latence d'une frappe de 2,7 ms (médiane). Le stream Wails n'est pas le facteur limitant. La mesure a imposé de regrouper toute sortie continue, ConPTY écrivant ligne par ligne.
- Seul Windows est pris en charge ; Linux et macOS (TERMINAL-011) demanderont une implémentation Unix (`creack/pty` ou `posix_openpt`) derrière la même API.
- Les streams sont récents dans Wails (3.1) : à surveiller lors des mises à jour de Wails.
