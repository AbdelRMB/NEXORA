# Architecture

NEXORA est un **seul processus Rust**, sans WebView : l'interface est écrite avec **GPUI** (le framework de l'éditeur Zed) et appelle directement les domaines ([ADR-0011](./adr/0011-migration-rust-skia.md), [ADR-0012](./adr/0012-interface-gpui.md)).

## Vue d'ensemble

```
┌────────────────────────── nexora.exe ───────────────────────────┐
│ nexora-app        démarrage, shell, vues, services de l'interface │
│ nexora-widgets    composants (écrits dans le projet sur GPUI)     │
│ nexora-ui         thème, textes traduits, raccourcis, accessibilité│
├──────────────────────────────────────────────────────────────────┤
│ nexora-discovery · nexora-projects · nexora-git · nexora-github · │
│ nexora-terminal                         domaines                  │
├──────────────────────────────────────────────────────────────────┤
│ nexora-platform · nexora-process · nexora-db · nexora-secrets ·   │
│ nexora-settings · nexora-jobs · nexora-i18n   infrastructure      │
├──────────────────────────────────────────────────────────────────┤
│ nexora-core       erreurs, identifiants, horloge, bus, pathguard  │
└──────────────────────────────────────────────────────────────────┘
        GPUI ─► Direct3D 11 ─► écran          AccessKit ─► UI Automation
```

## Couches

```
nexora-core ─► nexora-platform · nexora-process · nexora-db · nexora-secrets · nexora-settings · nexora-jobs · nexora-i18n
           ─► nexora-discovery · nexora-projects · nexora-git · nexora-github · nexora-terminal
           ─► nexora-app (vues, binaire nexora.exe)
GPUI ─► nexora-ui ─► nexora-widgets ─► nexora-app
```

- Les dépendances permises entre crates sont vérifiées par `cargo xtask check-layers`. `nexora-ui` et `nexora-widgets` ne connaissent aucun domaine. Entre domaines, `nexora-discovery` utilise `nexora-projects` (catalogue, marqueurs) et `nexora-git` (lecture de la configuration Git), jamais l'inverse.
- `unsafe` n'est permis que dans `nexora-platform`, chaque bloc justifié.
- Les vues appellent les domaines sur les threads d'arrière-plan de GPUI et reçoivent les changements par le bus d'événements.

## Démarrage

`crates/nexora-app/src/main.rs` et `startup.rs` :

1. calcule et crée les dossiers (`nexora-platform`, `NEXORA_DATA_DIR`) ;
2. ouvre les logs (masquage des secrets) ;
3. ouvre SQLite, sauvegarde la base si une migration est en attente et applique les migrations ;
4. crée le bus d'événements, charge les paramètres, construit le coffre de secrets, l'exécuteur de processus et le gestionnaire de tâches de fond ;
5. vérifie l'instance unique, puis ouvre la fenêtre à sa taille et à sa position enregistrées ;
6. après la première image : restauration des terminaux, découverte, lectures de statut Git, synchronisation GitHub.

À la fermeture, les terminaux et la disposition sont enregistrés. Une erreur de démarrage est affichée dans une boîte de dialogue native, traduite selon la langue du système.

## Interface

```
événement (clavier, souris, bus) ─► entités GPUI (cx.notify) ─► vues redessinées ─► mise en page (taffy interne à GPUI)
   ─► scène GPUI ─► Direct3D 11 ─► écran
```

- **Aucune image sans changement** : une vue n'est redessinée que si son état change (`cx.notify`).
- **Composants** : tous écrits dans le projet sur GPUI (`nexora-widgets`), sans bibliothèque tierce ; galerie avec `cargo xtask gallery`.
- **Accessibilité** : rôles, noms, états et actions AccessKit déclarés sur les éléments, exposés à UI Automation (Narrateur) ; chaque contrôle est atteint par Tab.
- **Threads** : un thread pour l'interface ; les tâches d'arrière-plan de GPUI pour les domaines ; un thread de lecture par terminal.

## Découverte des projets

```
démarrage, bouton, planification ─► tâche discovery.scan (priorité basse)
  └─ nexora-discovery
       plan (volumes, racines, exclusions)
       parcours : N travailleurs par volume ─► candidats
       rapprochement par lots ─► SQLite ─► discovery.projectsDiscovered
       projets disparus ─► discovery.projectsMissing
       progression ─► discovery.progress
```

Détail : [DISCOVERY.md](./DISCOVERY.md), [ADR-0006](./adr/0006-walker-maison.md).

## Statut Git

```
démarrage ─► file de nexora-git (favoris, puis le reste, étalé)
dépôt surveillé modifié ─► demande prioritaire
lignes visibles ─► demande de priorité « visible »
  └─ file : 4 lectures à la fois, la plus urgente d'abord
       git status --porcelain=v2 -z (nexora-process, lecture seule)
       analyse ─► SQLite ─► git.statusChanged (groupés) ─► vues
```

Les écritures (indexation, commit, push…) sont sérialisées par dépôt, publient `git.operationCompleted` et relisent le statut. Détail : [GIT.md](./GIT.md), [ADR-0007](./adr/0007-git-cli-uniquement.md).

## GitHub

```
nexora-github : client REST, file à priorités, cache ETag (SQLite), limites, hors ligne
  └─ jeton ◄─ coffre système (jamais la base ni l'interface)
rafraîchissement (manuel, périodique, remotes modifiés) ─► dépôts, branches, comparaisons ─► github_repositories
```

Détail : [GITHUB_INTEGRATION.md](./GITHUB_INTEGRATION.md), [ADR-0008](./adr/0008-client-github-maison.md), [ADR-0009](./adr/0009-authentification-github.md).

## Terminal

```
nexora-terminal::Session ◄─► ConPTY (nexora-process, Job Object)     (thread de lecture, tampon circulaire)
        │ contre-pression : le programme ralentit quand l'interface est en retard
        ▼
alacritty_terminal (grille VT) ─► vue GPUI (redessinée quand la sortie change)
nexora-terminal::Store ─► SQLite (profils, commandes, historique, disposition, contenu à restaurer)
```

Le panneau inférieur, la vue *Terminals* et l'onglet *Terminals* d'un projet sont trois surfaces du même ensemble : une seule affiche les terminaux à la fois. Détail : [TERMINAL.md](./TERMINAL.md).

## Flux des événements

1. Un domaine publie sur le bus de `nexora-core` (jamais bloquant, file bornée par abonné).
2. Les vues abonnées relisent l'état concerné ; un abonné en retard reçoit `core.busLagged` et relit tout son état.
