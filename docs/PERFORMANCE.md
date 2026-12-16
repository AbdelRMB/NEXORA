# Mesures et risques du prototype

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md)) : ce document décrit la version actuelle (Go, Wails, React). Les mesures ci-dessous concernent la version Go. La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

Mesures prises le 2026-12-16 sur la machine de développement : Windows 11, Intel Core i7-12700F, SSD NVMe WD PC SN530 512 Go et disque dur Seagate 1 To, Go 1.27.5, WebView2. Elles valident le jalon Prototype (critère de sortie de la roadmap) et répondent aux risques R-01, R-02, R-05, R-12 et R-14.

## 1. Terminal (R-01, R-14)

### Débit de bout en bout

Mesuré dans l'application réelle (build de développement piloté par le port de débogage de WebView2, voir [TERMINAL.md](./TERMINAL.md#mesurer)). La commande se chronomètre elle-même dans PowerShell : avec le contrôle de flux, le programme qui écrit attend que l'interface ait affiché la sortie, donc ce temps couvre ConPTY, la session Go, le stream Wails et le rendu de xterm.js.

| Scénario | Résultat | Plafond de ConPTY seul (sans NEXORA) |
|---|---|---|
| `cmd /c type` d'un fichier texte de 50 Mo (lignes de 100 octets) | 29,8 s, soit **1,7 Mo/s** | 2,2 Mo/s |
| `go build -a -x` (compilation verbeuse, des milliers de lignes de commandes) | 9,5 s | — |
| `seq` dans Git Bash | Non terminé en 2 min dans NEXORA | **0,16 Mo/s** : Git Bash (MSYS2) écrit lentement à travers ConPTY, indépendamment de NEXORA |
| Programme qui écrit par gros blocs (test `process`) | — | ~29 Mo/s |

NEXORA atteint presque le plafond de ConPTY : le débit d'un terminal est limité par la façon dont le programme écrit dans la console, pas par le transport.

**Correction apportée par la mesure** : la première mesure donnait 0,5 Mo/s. ConPTY écrit la sortie ligne par ligne ; chaque ligne partait dans sa propre trame (48 703 trames pour 5 Mo), et le coût fixe par trame dominait. La session regroupe désormais toute sortie qui coule en continu (trame précédente partie il y a moins de 20 ms) : 363 trames pour les mêmes 5 Mo.

### Latence

Temps entre une touche envoyée au shell et l'écho affiché par xterm.js, sur 60 frappes à l'invite PowerShell : **médiane 2,7 ms, 95ᵉ centile 3,8 ms, maximum 7,5 ms**. Une frappe isolée n'est jamais retardée par le regroupement.

### Mémoire et compatibilité

- La lecture du pseudo-terminal s'arrête au-delà de 1 Mo non affiché : la mémoire reste bornée quel que soit le volume de sortie (test `TestSessionFlowControl`).
- ConPTY exige Windows 10 1809 (build 17763) ; la version du système est lue au démarrage. Redimensionnement, code de sortie, saisie et arbre de processus tué sont testés sur Windows (`internal/process/pty_windows_test.go`).

## 2. Git bloqué par une demande d'identifiants (R-02)

Test `TestNetworkCommandNeverWaitsForCredentials` (`internal/git/prompt_test.go`) : `git ls-remote` contre un serveur HTTP local qui exige une authentification.

- **Avant correction : 88 s d'attente.** `GIT_TERMINAL_PROMPT=0` ne suffisait pas : Git appelait le programme `GIT_ASKPASS` hérité de l'environnement (VS Code en définit un dans ses terminaux), qui attendait une réponse dans VS Code.
- **Après correction : refus en 66 ms**, avec le code `GIT_AUTH_REQUIRED`. Toutes les commandes Git reçoivent `GIT_ASKPASS=""`, `SSH_ASKPASS=""` et `SSH_ASKPASS_REQUIRE=never` en plus de `GIT_TERMINAL_PROMPT=0` ; les identifiants ne viennent que du gestionnaire d'identifiants (Git Credential Manager). Le test pose lui-même un `askpass` qui attendrait 30 s, pour rester probant sans VS Code.
- Les lectures utilisent aussi `GCM_INTERACTIVE=never`, `--no-optional-locks` et un délai de 30 s.

## 3. Statut Git de nombreux dépôts (R-05)

Benchmark `BenchmarkRefreshAll` (`internal/git`) : 100 dépôts réels de 200 fichiers suivis, chacun avec 3 fichiers modifiés et 2 non suivis, lus avec 4 `git status` en parallèle.

- **100 dépôts en 0,98 s**, soit environ 10 ms par dépôt (environ 40 ms par appel de `git status`).
- Un rafraîchissement complet de quelques centaines de dépôts tient donc en quelques secondes, en tâche de fond et sans bloquer l'interface.

## 4. Durée du scan complet (R-12)

Scans complets de l'ordinateur relevés dans le log de l'application (`scan finished`), 12 scans du 2026-12-16 : 4 racines (dossier de l'utilisateur, puis chaque volume), environ **142 500 dossiers parcourus**, 384 élagués, 18 dépôts trouvés.

| Situation | Durée |
|---|---|
| Cache disque chaud (lancements successifs) | 2,2 à 3 s (médiane 3,0 s) |
| Premier scan après démarrage du PC (cache froid) | 28 à 52 s |

Le scan tourne à priorité CPU et E/S basse, en tâche de fond : l'interface reste utilisable pendant ce temps. Benchmark reproductible sur un arbre généré : `go test -bench ScanGeneratedTree ./internal/discovery` (781 dossiers en ~0,3 s).

## 5. Reproduire

| Mesure | Commande |
|---|---|
| Débit de ConPTY | `go test -run Throughput -v ./internal/process` |
| Regroupement de la sortie | `go test -run Groups -v ./internal/terminal` |
| R-02 | `go test -run NeverWaits -v ./internal/git` |
| R-05 | `go test -run XXX -bench RefreshAll -benchtime 3x ./internal/git` |
| R-12 (arbre généré) | `go test -run XXX -bench ScanGeneratedTree ./internal/discovery` |
| Terminal dans l'application | Voir [TERMINAL.md](./TERMINAL.md#mesurer) |

## Migration vers Rust

Objectifs de la version Rust, mesurés pendant le prototype (R01) puis avant la bascule (R12), sur la même machine :

| Indicateur | Version Go + WebView | Cible Rust |
|---|---|---|
| Mémoire au repos (5 projets ouverts, 3 terminaux) | objectif < 250 Mo | < 80 Mo |
| Processeur au repos | variable | 0 % (rendu à la demande) |
| Première image affichée | objectif < 2 s | < 400 ms |
| Latence de frappe du terminal | objectif < 16 ms | < 8 ms (médiane) |
| Défilement de 10 000 projets | 60 images/s | 120 images/s |
| Taille du binaire | ~24 Mo + WebView2 | < 30 Mo, sans dépendance d'exécution |

Méthode : mémoire privée et ensemble de travail lus par `GetProcessMemoryInfo` après 30 s d'inactivité ; processeur par `GetProcessTimes` sur 30 s ; latence de frappe par le mode de mesure du terminal ; images perdues comptées par la boucle de rendu.
