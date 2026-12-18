# Mesures et risques du prototype

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md), interface avec GPUI : [ADR-0012](./adr/0012-interface-gpui.md)) : ce document décrit la version actuelle (Go, Wails, React). Les mesures ci-dessous concernent la version Go. La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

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

## Prototype Rust (R01)

Prototype jetable `prototypes/r01` (Rust + GPUI, [ADR-0012](./adr/0012-interface-gpui.md)) : fenêtre, champ de recherche, liste de 10 000 projets (projets réels de `nexora.db` en lecture seule, complétés par des projets fictifs), carte de texte (accents, emojis, écritures non latines), bouton, 3 terminaux PowerShell. Mode `--measure` : 30 s de repos, 5 s de défilement d'une ligne par image, 40 frappes, `cmd /c type` d'un fichier de 10 Mo ; rapport JSON. Machine : RTX 3060 Ti, écran 240 Hz, build release.

| Critère | Seuil | Prototype GPUI |
|---|---|---|
| Mémoire au repos (fenêtre, liste de 10 000 lignes, 3 terminaux) | < 80 Mo | Ensemble de travail **71 Mo** ✅ ; mémoire privée **97 Mo** ⚠️ (73 Mo sans terminal ; ≈ 54 Mo pour l'initialisation de GPUI et de DirectWrite) |
| Processeur au repos | 0 % sur 30 s | **Aucune image** dessinée en 30 s ✅ ; 0,78 % d'un cœur (threads de fond, à identifier) ⚠️ |
| Première image | < 400 ms | **211 ms** ✅ |
| Latence de frappe du terminal | < 8 ms (médiane), < 16 ms (99e centile) | **7,6 ms · 13,2 ms** ✅ (mesurée jusqu'à l'image suivant l'écho : borne haute) |
| Débit du terminal | ≥ version Go (1,7 Mo/s) | **2,09 Mo/s** ✅ (plafond de ConPTY : 2,2 Mo/s) |
| Défilement de la liste | aucune image perdue à 120 Hz | **1 197 images en 5 s à 240 Hz, 4 perdues** ✅ |
| Saisie AZERTY et IME | tous les caractères français | **Validé à la main** (touches mortes, `AltGr`, IME) ✅ |
| Narrateur | 3 contrôles annoncés (rôle et nom) | **Vérifié par UI Automation** : `Edit` (recherche), `List` et `ListItem` (projets), `Button` (lancement), `Document` (terminal) ✅ |

**Décision : GO pour GPUI** (2026-12-16) ; l'objectif de mémoire est révisé en « ensemble de travail < 80 Mo, mémoire privée < 100 Mo ».

**Processeur au repos** (identifié en phase R04) : le thread `VSyncProvider` du moteur Windows de GPUI se réveille à chaque rafraîchissement de l'écran et invalide chaque fenêtre, même inchangée (≈ 1 % d'un cœur sur une fenêtre vide). Aucune image n'est redessinée, mais le réveil ne peut pas être supprimé sans modifier GPUI. **Décision du 2026-12-17 : accepté** ; NEXORA n'entretient pas de copie modifiée de GPUI. La mesure est refaite en phase R12.

Mémoire privée par étape : démarrage 2 Mo ; GPUI et DirectWrite initialisés 54 Mo ; fenêtre 65 Mo ; première image 72 Mo ; 3 terminaux 86 Mo ; repos 97 Mo ; après 10 Mo de sortie dans un terminal 130 Mo (historique du terminal).

**Comparaison avec un premier prototype sur Skia (abandonné)** : 202 Mo de mémoire privée au repos avec Direct3D 12 (le pilote graphique en représentait ≈ 170 Mo), première image en 574 ms ; même débit et même fluidité de défilement.

## Migration vers Rust

Objectifs de la version Rust, mesurés pendant le prototype (R01) puis avant la bascule (R12), sur la même machine :

| Indicateur | Version Go + WebView | Cible Rust |
|---|---|---|
| Mémoire au repos (5 projets ouverts, 3 terminaux) | objectif < 250 Mo | Ensemble de travail < 80 Mo, mémoire privée < 100 Mo |
| Processeur au repos | variable | 0 % (rendu à la demande) |
| Première image affichée | objectif < 2 s | < 400 ms |
| Latence de frappe du terminal | objectif < 16 ms | < 8 ms (médiane) |
| Défilement de 10 000 projets | 60 images/s | 120 images/s |
| Taille du binaire | ~24 Mo + WebView2 | < 30 Mo, sans dépendance d'exécution |

Méthode : mémoire privée et ensemble de travail lus par `GetProcessMemoryInfo` après 30 s d'inactivité ; processeur par `GetProcessTimes` sur 30 s ; latence de frappe par le mode de mesure du terminal ; images perdues comptées par la boucle de rendu.

### Mesures de la version Rust (R12, MIG-131)

Mesures du 2026-12-18 sur la machine du prototype (Intel Core i7-12700F, RTX 3060 Ti, écran 240 Hz, Windows 11), build `release` (`opt-level = "s"`, LTO complet). Données : 18 projets, 18 dépôts GitHub classés, 3 terminaux PowerShell restaurés, scan de l'ordinateur au démarrage.

| Indicateur | Cible | Mesure | |
|---|---|---|---|
| Première image affichée | < 400 ms | **246 à 295 ms** (temps écrit dans le log : `first frame shown`) | ✅ |
| Mémoire privée au repos | < 100 Mo | **93 Mo** (79 Mo sans terminal) | ✅ |
| Ensemble de travail au repos | < 80 Mo | **81 à 83 Mo** (71 Mo sans terminal) | ⚠️ |
| Processeur au repos | 0 % | **Aucune image redessinée** ; 0,8 à 1,7 % d'un cœur (réveil du `VSyncProvider` de GPUI, accepté en R04) | ⚠️ accepté |
| Latence de frappe du terminal | < 8 ms (médiane) | **7,1 ms** médiane, 9,1 ms au 95e centile, 16 ms au plus (200 frappes) | ✅ |
| Défilement de 10 000 projets | 120 images/s | **240 images/s** (1 200 images en 5 s, 0 à 3 perdues), `DataList` de 10 000 lignes | ✅ |
| Taille du binaire | < 30 Mo | **22,3 Mo** (31,5 Mo avec `opt-level = 3`), sans dépendance d'exécution | ✅ |

Corrections faites pendant la mesure :

- **Première image** : les terminaux enregistrés étaient rouverts avant la première image, qui attendait le démarrage de leurs shells (435 à 545 ms). Ils sont rouverts juste après.
- **Mémoire** : chaque terminal réservait tout son tampon de restauration (2 Mo par défaut) dès l'ouverture ; il grandit maintenant avec la sortie (mémoire privée : 101 → 93 Mo).
- **Taille** : `opt-level = "s"` au lieu de `3`. Première image, latence de frappe, mémoire et défilement sont identiques à la mesure près ; le profil `release-fast` garde `opt-level = 3` pour comparer.

L'ensemble de travail dépasse la cible de 1 à 3 Mo avec trois terminaux : chacun coûte environ 4 Mo (grille, historique, rendu du texte). Windows réduit cet ensemble quand la mémoire manque ; la mémoire privée, qui ne se réduit pas, est sous sa cible.

Reproduire :

| Mesure | Commande |
|---|---|
| Première image | Lancer `nexora.exe`, lire `first frame shown` (champ `ms`) dans le log |
| Latence de frappe | `NEXORA_TERMINAL_METRICS=1`, puis taper dans un terminal : résumé dans le log toutes les 100 frappes |
| Défilement | `cargo run --release -p nexora-widgets --example list_bench` (10 000 lignes, une ligne par image pendant 5 s, résultat en JSON) |
| Mémoire et processeur | Compteurs du processus (`Get-Process nexora` : `WorkingSet64`, `PrivateMemorySize64`, `TotalProcessorTime`) après 60 s, puis sur 30 s |
