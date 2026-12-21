# ADR-0010 : Pseudo-terminal ConPTY direct

- **Statut** : Accepté
- **Date** : 2026-12-16
- **Tâche** : TERMINAL-001, TERMINAL-003

## Contexte

Le terminal intégré lance un shell (PowerShell, CMD, Git Bash, WSL…) dans un pseudo-terminal et affiche sa sortie. Il faut :

- un pseudo-terminal Windows (ConPTY, Windows 10 1809 et plus) redimensionnable ;
- que le shell et tous ses descendants meurent avec le terminal ou avec NEXORA, même en cas de plantage ;
- respecter la règle du projet : tout processus est lancé par `nexora-process` ;
- transporter un flux continu, parfois massif (une compilation verbeuse, `cat` d'un gros fichier), dans l'ordre, sans saturer la mémoire ni figer l'interface ;
- ne pas ouvrir de port réseau local.

## Options envisagées

1. **Une bibliothèque de pseudo-terminal** : ajoute une dépendance et cache le lancement du processus, ce qui empêche de le placer dans un Job Object avant qu'il s'exécute.
2. **ConPTY direct par l'API Windows** : `CreatePseudoConsole`, `ResizePseudoConsole`, `ClosePseudoConsole` et `CreateProcess` avec `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`. Environ 200 lignes à maintenir.

## Décision

ConPTY est appelé directement (`nexora-process`), et la sortie passe par un canal interne au processus.

- Le programme démarre suspendu, entre dans un Job Object `KILL_ON_JOB_CLOSE`, puis reprend : aucun de ses descendants ne peut s'en échapper, et la fermeture du dernier handle (fin normale ou plantage de NEXORA) les tue tous.
- La sortie est transportée en octets bruts, y compris un caractère UTF-8 coupé entre deux lectures.
- La lecture du pseudo-terminal s'arrête quand trop de sortie attend d'être affichée : le programme qui écrit attend alors, comme dans un terminal natif.

## Conséquences

- Aucune dépendance ajoutée ; le code ConPTY est testé sur Windows (sortie, entrée, code de sortie, redimensionnement, arbre de processus tué, débit).
- ConPTY limite le débit : 2,2 Mo/s au plus pour un programme qui écrit ligne par ligne ([PERFORMANCE.md](../PERFORMANCE.md)).
- Seul Windows est pris en charge ; Linux et macOS (TERMINAL-011) demanderont une implémentation Unix derrière la même API.
