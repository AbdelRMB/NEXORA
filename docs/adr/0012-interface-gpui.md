# ADR-0012 : Interface native avec GPUI

- **Statut** : Accepté
- **Date** : 2026-12-16
- **Tâche** : MIG-008

## Contexte

L'[ADR-0011](./0011-migration-rust-skia.md) a décidé la migration de NEXORA vers Rust, sans WebView, avec une interface dessinée par Skia et un framework d'interface entièrement écrit dans le projet (`nexora-ui`). Le prototype de la phase R01, commencé sur cette base, a montré :

- que Skia tient le rendu (texte, effets, 120 images/s au défilement de 10 000 lignes), le débit du terminal (2,2 Mo/s, le plafond de ConPTY) et la latence de frappe (médiane 1,5 ms) ;
- que le framework maison représenterait le plus gros chantier de la migration : arbre d'éléments, mise en page, focus, saisie, IME, accessibilité, animations, tout est à écrire avant la première vraie vue ;
- que la mémoire d'une interface rendue par la carte graphique est dominée par le pilote : sur une carte NVIDIA, l'application seule pèse moins de 20 Mo, mais l'appareil Direct3D 12 et la première image en ajoutent environ 170 Mo. Le rendu logiciel (WARP) tombe à 79 Mo.

Le propriétaire du projet choisit de construire l'interface avec **GPUI**, le framework de l'éditeur Zed.

## Options envisagées

1. **Skia + framework maison** (ADR-0011) : liberté totale, mais des semaines de travail avant la première vue.
2. **GPUI** : framework complet et éprouvé par Zed (éditeur, terminaux, splits, panneau Git), rendu par la carte graphique (Direct3D 11 sous Windows), mise en page flexbox (`taffy`), focus, actions et raccourcis, texte et IME, animations, listes virtualisées (`uniform_list`, `list`), accessibilité AccessKit, tests sans fenêtre. Publié sur crates.io (`gpui` 0.3, Apache-2.0). Pas encore en version 1.0 : l'API évolue.
3. **GPUI + gpui-component** (60+ composants prêts) : plus rapide encore, mais l'aspect et le comportement des composants seraient ceux d'une bibliothèque tierce.

## Décision

L'interface de NEXORA est écrite avec **GPUI**, et **tous les composants sont écrits dans le projet** sur GPUI (`nexora-widgets`), sans bibliothèque de composants tierce. Le reste de l'ADR-0011 est inchangé : Rust, backend, base de données au format goose, terminal `alacritty_terminal`, sobriété, données conservées.

### Ce qui change dans la stack

| Couche | ADR-0011 | ADR-0012 |
|---|---|---|
| Fenêtres, entrées, IME | `winit` | GPUI (`gpui_platform`) |
| Rendu | Skia (Direct3D 12) | GPUI (Direct3D 11 sous Windows) |
| Texte | Paragraphes Skia | Système de texte de GPUI (DirectWrite sous Windows) |
| Mise en page | `taffy` | GPUI (`taffy` interne) |
| Accessibilité | AccessKit directement | AccessKit intégré à GPUI (rôles, noms, actions) |
| Framework d'interface | `nexora-ui` complet, maison | GPUI ; `nexora-ui` devient une couche fine : thème, textes traduits (`Msg`), registre des raccourcis, état de la fenêtre, outils de test |
| Composants | `nexora-widgets` dessinés en Skia | `nexora-widgets` écrits sur GPUI |
| Licences ajoutées | — | zlib (`foldhash`, `slotmap`, dépendances de GPUI), approuvée le 2026-12-16 |

## Résultats du prototype R01

Le prototype GPUI (`prototypes/r01`) tient la première image (211 ms), le défilement de 10 000 lignes à 240 Hz (4 images perdues sur 5 s), la latence de frappe (7,6 ms en médiane), le débit du terminal (2,09 Mo/s, au plafond de ConPTY) et l'accessibilité (champ, liste, bouton et terminal exposés à UI Automation). Mémoire au repos avec 3 terminaux : 71 Mo d'ensemble de travail, 97 Mo de mémoire privée, contre 202 Mo pour le prototype Skia. Détail : [PERFORMANCE.md](../PERFORMANCE.md#prototype-rust-r01).

Leçon d'architecture : chaque zone qui se met à jour souvent (terminal, listes) est une vue GPUI à part, affichée en cache ; une seule vue pour toute la fenêtre faisait tomber le défilement à 30 images/s.

## Conséquences

- **Plus simple** : la boucle de rendu, la mise en page, le focus, les raccourcis, la saisie de texte, l'IME, les listes virtualisées et l'accessibilité sont fournis ; la phase R04 se réduit à une couche d'intégration. Le terminal suit le modèle éprouvé de Zed (`alacritty_terminal` rendu par GPUI).
- **Plus difficile** : GPUI n'est pas en version 1.0 ; la version est figée dans `Cargo.lock` et chaque montée de version est une tâche à part, vérifiée par les tests de l'interface. Les composants restent à écrire, en particulier le champ de texte (GPUI fournit les primitives de saisie, pas le composant).
- **Mémoire** : comme toute interface rendue par la carte graphique, GPUI charge le pilote graphique ; GPUI et DirectWrite occupent ≈ 54 Mo dès le démarrage. L'objectif initial (< 80 Mo) est révisé après le prototype en « ensemble de travail < 80 Mo, mémoire privée < 100 Mo » (71 Mo et 97 Mo mesurés), validé par le propriétaire le 2026-12-16 ; la phase R01 se conclut sur un **GO**.
- **Supprimé de la stack** : `skia-safe`, `winit`, l'usage direct d'AccessKit, le framework de rendu maison et la gestion des binaires Skia précompilés.
- **À revoir** : si GPUI devenait inutilisable (abandon, rupture d'API bloquante), la couche `nexora-ui` limite ce qui dépend directement de GPUI dans les vues.
