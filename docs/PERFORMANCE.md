# Mesures de performance

> Mesures prises sur la machine de développement : Windows 11, Intel Core i7-12700F, SSD NVMe. Celles de la version actuelle sont dans la section [Mesures](#mesures-r12-mig-131).

## Prototype (R01)

Prototype jetable `prototypes/r01` (Rust + GPUI, [ADR-0012](./adr/0012-interface-gpui.md)) : fenêtre, champ de recherche, liste de 10 000 projets (projets réels de `nexora.db` en lecture seule, complétés par des projets fictifs), carte de texte (accents, emojis, écritures non latines), bouton, 3 terminaux PowerShell. Mode `--measure` : 30 s de repos, 5 s de défilement d'une ligne par image, 40 frappes, `cmd /c type` d'un fichier de 10 Mo ; rapport JSON. Machine : RTX 3060 Ti, écran 240 Hz, build release.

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
