# Mesures de performance

> Mesures prises sur la machine de développement : Windows 11, Intel Core i7-12700F, SSD NVMe. Celles de la version actuelle sont dans la section [Mesures](#mesures-r12-mig-131).

## Prototype (R01)

Prototype jetable, retiré du dépôt depuis (Rust + GPUI, [ADR-0012](./adr/0012-interface-gpui.md)) : fenêtre, champ de recherche, liste de 10 000 projets (projets réels de `nexora.db` en lecture seule, complétés par des projets fictifs), carte de texte (accents, emojis, écritures non latines), bouton, 3 terminaux PowerShell. Mode `--measure` : 30 s de repos, 5 s de défilement d'une ligne par image, 40 frappes, `cmd /c type` d'un fichier de 10 Mo ; rapport JSON. Machine : RTX 3060 Ti, écran 240 Hz, build release.

| Critère | Seuil | Prototype GPUI |
|---|---|---|
| Mémoire au repos (fenêtre, liste de 10 000 lignes, 3 terminaux) | < 80 Mo | Ensemble de travail **71 Mo** ✅ ; mémoire privée **97 Mo** ⚠️ (73 Mo sans terminal ; ≈ 54 Mo pour l'initialisation de GPUI et de DirectWrite) |
| Processeur au repos | 0 % sur 30 s | **Aucune image** dessinée en 30 s ✅ ; 0,78 % d'un cœur (threads de fond, à identifier) ⚠️ |
| Première image | < 400 ms | **211 ms** ✅ |
| Latence de frappe du terminal | < 8 ms (médiane), < 16 ms (99e centile) | **7,6 ms · 13,2 ms** ✅ (mesurée jusqu'à l'image suivant l'écho : borne haute) |
| Débit du terminal | ≥ 1,7 Mo/s | **2,09 Mo/s** ✅ (plafond de ConPTY : 2,2 Mo/s) |
| Défilement de la liste | aucune image perdue à 120 Hz | **1 197 images en 5 s à 240 Hz, 4 perdues** ✅ |
| Saisie AZERTY et IME | tous les caractères français | **Validé à la main** (touches mortes, `AltGr`, IME) ✅ |
| Narrateur | 3 contrôles annoncés (rôle et nom) | **Vérifié par UI Automation** : `Edit` (recherche), `List` et `ListItem` (projets), `Button` (lancement), `Document` (terminal) ✅ |

**Décision : GPUI retenu** (2026-12-16) ; l'objectif de mémoire est révisé en « ensemble de travail < 80 Mo, mémoire privée < 100 Mo ».

**Processeur au repos** (identifié en phase R04) : le thread `VSyncProvider` du moteur Windows de GPUI se réveille à chaque rafraîchissement de l'écran et invalide chaque fenêtre, même inchangée (≈ 1 % d'un cœur sur une fenêtre vide). Aucune image n'est redessinée, mais le réveil ne peut pas être supprimé sans modifier GPUI. **Décision du 2026-12-17 : accepté** ; NEXORA n'entretient pas de copie modifiée de GPUI. La mesure est refaite en phase R12.

Mémoire privée par étape : démarrage 2 Mo ; GPUI et DirectWrite initialisés 54 Mo ; fenêtre 65 Mo ; première image 72 Mo ; 3 terminaux 86 Mo ; repos 97 Mo ; après 10 Mo de sortie dans un terminal 130 Mo (historique du terminal).

**Comparaison avec un premier prototype sur Skia (abandonné)** : 202 Mo de mémoire privée au repos avec Direct3D 12 (le pilote graphique en représentait ≈ 170 Mo), première image en 574 ms ; même débit et même fluidité de défilement.

## Objectifs

Objectifs mesurés pendant le prototype (R01) puis avant la première version (R12), sur la même machine :

| Indicateur | Cible |
|---|---|
| Mémoire au repos (5 projets ouverts, 3 terminaux) | Ensemble de travail < 80 Mo, mémoire privée < 100 Mo |
| Processeur au repos | 0 % (rendu à la demande) |
| Première image affichée | < 400 ms |
| Latence de frappe du terminal | < 8 ms (médiane) |
| Défilement de 10 000 projets | 120 images/s |
| Taille du binaire | < 30 Mo, sans dépendance d'exécution |

Méthode : mémoire privée et ensemble de travail lus par `GetProcessMemoryInfo` après 30 s d'inactivité ; processeur par `GetProcessTimes` sur 30 s ; latence de frappe par le mode de mesure du terminal ; images perdues comptées par la boucle de rendu.

### Mesures (R12, MIG-131)

Mesures du 2026-12-18 sur la machine du prototype (Intel Core i7-12700F, RTX 3060 Ti, écran 240 Hz, Windows 11), build `release` (`opt-level = "s"`, LTO complet). Données : 18 projets, 18 dépôts GitHub classés, 3 terminaux PowerShell restaurés, scan de l'ordinateur au démarrage.

| Indicateur | Cible | Mesure | |
|---|---|---|---|
| Première image affichée | < 400 ms | **246 à 295 ms** (temps écrit dans le log : `first frame shown`) | ✅ |
| Mémoire privée au repos | < 100 Mo | **93 Mo** (79 Mo sans terminal) | ✅ |
| Ensemble de travail au repos | < 80 Mo | **81 à 83 Mo** (71 Mo sans terminal) | ⚠️ |
| Processeur au repos | 0 % | **Aucune image redessinée** ; 0,8 à 1,7 % d'un cœur (réveil du `VSyncProvider` de GPUI, accepté en R04) | ⚠️ accepté |
| Latence de frappe du terminal | < 8 ms (médiane) | **7,1 ms** médiane, 9,1 ms au 95e centile, 16 ms au plus (200 frappes) | ✅ |
| Défilement de 10 000 projets | 120 images/s | **240 images/s** (1 200 images en 5 s, 0 à 3 perdues), `DataList` de 10 000 lignes | ✅ |
| Taille du binaire | < 30 Mo | **22,3 Mo** (31,5 Mo avec `opt-level = 3`), sans dépendance d'exécution ; 74 Mo depuis l’éditeur de code, voir plus bas | ✅ alors |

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

## Mesures sur les données de référence (PERF-001 à PERF-008)

Mesures du 2026-12-25 sur la machine du prototype (Intel Core i7-12700F, SSD NVMe, Windows 11), profil `release-fast`. Données faites par `crates/nexora-app/examples/perf.rs` : 500 projets, dont 300 dépôts Git (un de 50 000 commits), 5 000 tâches, 5 000 notes et une arborescence de 200 000 dossiers. Médiane de onze mesures, sauf pour les scans et le statut des 300 dépôts. La première image, la mémoire et le processeur sont ceux de l'application, compilée avec le même profil et les vérifications de développement.

| Mesure | Objectif | Résultat |
|---|---|---|
| Première image (500 projets) | < 400 ms | **258 à 276 ms** ✅ |
| Scan de 200 000 dossiers | – | **4,5 s** |
| Scan d'un million de dossiers | < 5 min | ≈ 23 s, **extrapolé** des 200 000 dossiers |
| Nouveau scan de 300 dépôts | < 30 s | **0,96 s** ✅ |
| Lecture du catalogue de 500 projets | < 100 ms | **2,9 ms** ✅ |
| Statut d'un dépôt | < 300 ms | **25 ms**, 26 ms avec 50 000 commits ✅ |
| Vue Git complète d'un dépôt | – | **46 ms** |
| Première page du graphe, 50 000 commits | – | **177 ms** |
| Statut des 300 dépôts | – | **4,2 s** |
| Catalogue de 5 000 tâches, de 5 000 notes | – | **7,7 ms** et **15 ms** |
| Recherche dans tout | – | **0,7 ms** |
| Mémoire au repos (500 projets) | privée < 100 Mo, ensemble de travail < 80 Mo | **109 Mo** et **103 Mo** ⚠️ |
| Processeur au repos | 0 % | 0,3 à 0,8 % d'un cœur (réveil de GPUI, accepté) |

Les objectifs de mémoire visaient cinq projets : avec cent fois plus, ils sont dépassés de 9 et 23 Mo.

**Non mesuré** : une machine modeste (4 cœurs, disque dur, 8 Go) et l'ouverture de la page GitHub avec un vrai compte.

### Longue session

`crates/nexora-e2e/tests/endurance.rs` refait le même travail en boucle (toutes les pages, tous les onglets d'un projet, un terminal ouvert puis fermé) et surveille le processus. Le test échoue si la fin dépasse le début de 40 Mo, 6 threads ou 150 handles.

Session d'une heure, 640 tours : threads et handles stables (76 et 733), mais mémoire privée de 96 à 112 Mo, soit environ 4 Ko par page ouverte. Cause : les écouteurs d'événements d'une page fermée attendaient leur événement pour disparaître, et certains n'arrivent jamais. Corrigé (`nexora_ui::state`) : après 600 changements de page, 101 Mo au début comme à la fin. Le test `a_page_left_keeps_nothing` vérifie qu'aucune vue fermée ne reste.

### Taille du binaire

**74 Mo**, pour un objectif de 30 Mo : **objectif non tenu**. Il faisait 22 Mo avant l'éditeur de code. Les grammaires `tree-sitter` prennent environ 33 Mo de tables (SQL 13, C# 5, C++ et TypeScript 3 chacun), lues par Windows seulement quand un fichier du langage s'ouvre ; le code compte pour 29 Mo. Ces tables se compressent dix fois : l'installateur fait **12,7 Mo**. Retirer SQL ramènerait le binaire à 61 Mo, au prix de sa coloration précise et de son plan.

### Bornes de ce qui est gardé

| Donnée | Borne |
|---|---|
| Cache GitHub | Taille des paramètres, purge automatique ; 60 listes de recherche |
| Sortie d'un terminal | Lignes et taille des paramètres |
| Fichiers ouverts en mémoire | 8 projets : au-delà, les onglets du plus ancien sont relus du disque (jamais ceux qui ont des modifications non enregistrées) |
| Liste d'un dossier, d'un statut Git | 20 000 et 5 000 entrées |
| Sortie d'un programme | 16 Mo par flux |
| Historique de navigation, de la palette | 50 et 300 entrées |
| Notifications, journal des extensions | 30 jours ; 50 entrées par extension |

### Robustesse

| Panne | Comportement vérifié |
|---|---|
| Programme tué pendant des écritures | Quatre fois de suite : base intègre, aucune transaction à moitié écrite (test) |
| Base verrouillée par un autre programme | `DB_BUSY`, lectures toujours possibles, écriture possible ensuite (test) |
| Disque plein | `DISK_FULL` ; un fichier enregistré garde son ancien contenu (écriture à côté puis renommage) ; non reproduit sur un vrai disque plein |
| Téléchargement d'une mise à jour interrompu | Reprise (test) |
| Git absent ou retiré | `GIT_NOT_INSTALLED` (test) |
| Dossier disparu pendant un scan | Compté et ignoré |
| Disque retiré pendant un scan | Parcours de ce disque arrêté, état `unavailable`, projets gardés (test avec un vrai lecteur `subst` retiré en cours de parcours) |

```powershell
cargo run --profile release-fast -p nexora-app --example perf -- <dossier vide> [dossiers]
cargo test -p nexora-e2e --test endurance -- --ignored --nocapture   # NEXORA_ENDURANCE_MINUTES=60
```

## Sortie continue d'un terminal

Relevé du 2026-12-25, build de développement, un programme qui écrit sans arrêt : la fenêtre était redessinée environ 230 fois par seconde et occupait 94 % d'un cœur. Les images sont maintenant espacées d'au moins 8 ms : environ 60 par seconde, 27 % d'un cœur. Latence d'une frappe inchangée (médiane 9,4 puis 9,7 ms).
