# Documentation — NEXORA

> **Version documentée** : `0.0.0` (fondations, design system, cœur de l'application, découverte des projets, liste des projets, lecture du statut Git et terminal : phases 00 à 03, MVP des phases 04 à 07)
> **Dernière mise à jour** : 2026-12-17

Ce fichier décrit **ce qui existe réellement** dans le projet. Il est mis à jour à chaque changement de comportement, d'architecture, de commande, de configuration, de schéma de base, d'API interne ou de procédure.

- Vision et fonctionnalités prévues : [README.md](./README.md)
- Guide de développement : [docs/DEVELOPMENT.md](./docs/DEVELOPMENT.md)
- Architecture : [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)
- Décisions d'architecture : [docs/adr/](./docs/adr/)
- Traductions : [docs/I18N.md](./docs/I18N.md)
- Projets : [docs/PROJECTS.md](./docs/PROJECTS.md)
- Git : [docs/GIT.md](./docs/GIT.md)
- GitHub : [docs/GITHUB_INTEGRATION.md](./docs/GITHUB_INTEGRATION.md)
- Tests : [docs/TESTING.md](./docs/TESTING.md) ; mesures du prototype : [docs/PERFORMANCE.md](./docs/PERFORMANCE.md)
- Sécurité : [docs/SECURITY.md](./docs/SECURITY.md) (mesures) et [SECURITY.md](./SECURITY.md) (signalement)
- Licence : [LICENSE](./LICENSE) ; licences tierces : [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md)

---

## Sommaire

1. [État du projet](#1-état-du-projet)
2. [Structure du dépôt](#2-structure-du-dépôt)
3. [Architecture](#3-architecture)
4. [Installation et commandes](#4-installation-et-commandes)
5. [Configuration](#5-configuration)
6. [Base de données](#6-base-de-données)
7. [API interne (services liés et événements)](#7-api-interne-services-liés-et-événements)
8. [Sécurité](#8-sécurité)
9. [Tests et qualité](#9-tests-et-qualité)
10. [Intégration continue](#10-intégration-continue)
11. [Conventions](#11-conventions)
12. [Licence](#12-licence)
13. [Historique de la documentation](#13-historique-de-la-documentation)

---

## 1. État du projet

Les fondations techniques, le design system et le cœur de l'application (erreurs, événements, logs, base de données, processus, secrets, tâches de fond, paramètres) sont en place. La **découverte des projets** (Phase 03) parcourt les disques et range les dépôts GitHub trouvés. La **liste des projets** (début de la Phase 04) affiche leur langage, leur branche et leur **statut Git**, lu par `git` (début de la Phase 05) ; les projets favoris sont épinglés dans la barre latérale. Le **gestionnaire de terminaux** (MVP de la Phase 07) ouvre plusieurs terminaux en onglets et en splits, rattachés aux projets, avec des profils, des commandes enregistrées soumises au consentement et la restauration au démarrage. Les autres modules (tâches, notes, snippets, environnements, workspaces…) ne sont pas encore implémentés : leurs vues indiquent qu'ils ne sont pas disponibles.

> **Migration vers Rust décidée** ([ADR-0011](./docs/adr/0011-migration-rust-skia.md), [ADR-0012](./docs/adr/0012-interface-gpui.md)) : NEXORA sera réécrit en Rust, avec une interface native écrite avec GPUI, sans WebView. **Aucune fonctionnalité n'est encore portée** (seul l'outillage Rust existe, section 4) : ce document décrit la version actuelle en Go, Wails et React, et sera mis à jour au fil de la migration, seulement pour ce qui est réellement livré.

| Élément | État |
|---|---|
| Migration vers Rust | Interface avec GPUI (ADR-0012). Phase R01 terminée : prototype GPUI mesuré et validé (`prototypes/r01`, voir docs/PERFORMANCE.md). Phase R02 terminée : cœur, plateforme Windows, exécution des processus, secrets, logs, paramètres et tâches de fond. Phase R03 terminée : base de données compatible avec celle de la version Go (mêmes migrations goose, 122 requêtes portées, sauvegardes). Phase R04 terminée : `nexora.exe` ouvre une fenêtre GPUI vide ; fondations de l'interface prêtes (thème, polices, raccourcis, saisie, couches, listes virtualisées, accessibilité, tests sans fenêtre). Phase R05 terminée : composants natifs de l'interface (crate `nexora-widgets`), réunis dans une galerie de développement (`cargo xtask gallery`). Phase R06 terminée : traductions Fluent converties depuis les catalogues de la version Go (anglais, français, pseudo-langue `en-XA`), langue suivie à chaud, formats des nombres, tailles, durées et dates, erreur de démarrage traduite. Phase R07 terminée : shell natif (disposition, routeur, palette de commandes, tableau de bord, paramètres Général et Apparence, tâches de fond). Phase R00 terminée : espace de travail Cargo (16 crates vides et `xtask`), outillage (`cargo xtask`), règles de couches, contrôle des licences (`cargo-deny`), job CI. **Aucune fonctionnalité n'est encore portée** : l'application distribuée reste la version Go |
| Application desktop (Go + Wails v3) | Fenêtre principale qui retient sa taille et sa position ; instance unique |
| Frontend (React 19 + TypeScript strict) | Shell d'application, routage, palette de commandes, raccourcis clavier ; tableau de bord et paramètres (langue, apparence) enregistrés par le backend ; tâches de fond dans la barre de statut ; erreur de vue contenue dans sa route |
| Design system | Tokens, thèmes sombre et clair, couleur d'accent, polices embarquées, bibliothèque de composants accessibles (`shared/ui`), galerie en développement ; `CodeBlock` (code coloré par Shiki chargé à la demande, copie, numéros de ligne) ; captures de contrôle en pseudo-langue |
| Base de données | SQLite : une connexion d'écriture et des connexions de lecture, migrations goose précédées d'une sauvegarde, refus d'une base plus récente ; schéma de base (paramètres, projets, étiquettes, activité récente) ; sauvegarde quotidienne en rotation (7), sauvegarde manuelle et restauration au redémarrage (*Settings › General*), vérification d'intégrité deux minutes après le démarrage |
| Cœur (Go) | Erreurs à codes stables, bus d'événements et pont vers le frontend, validation des chemins, exécution sécurisée de programmes, coffre de secrets, masquage des secrets dans les logs, tâches de fond, registre de paramètres |
| Logs | Fichier JSON avec rotation quotidienne et rétention de 14 jours, niveau réglable à chaud ; erreurs du frontend incluses ; en développement, sortie console colorée |
| Découverte des projets | Recherche automatique des dépôts GitHub de tout l'ordinateur à chaque lancement (lecture seule, priorité basse, pause et annulation), relançable sans redémarrer ; exclusions système, par défaut et de l'utilisateur ; branche et remotes lus sans lancer `git` ; clones d'un même dépôt ; projets disparus ; ajout manuel d'un dossier ; suppression d'un projet de l'ordinateur (Corbeille, confirmation). Indicateur dans la barre de statut. Voir [docs/DISCOVERY.md](./docs/DISCOVERY.md) |
| Projets | Liste de tous les projets : recherche floue surlignée, filtres combinables (favoris, récents, tags, langages, technologies, disques, GitHub, état Git), tris, regroupements, liste ou cartes, vues sauvegardées, sélection multiple et actions groupées, menu contextuel, raccourcis (`Ctrl+P`, `F`, `Entrée`, `Ctrl+Entrée`, ``Ctrl+` ``) ; statuts archivé et masqué ; tags (création, renommage, fusion, suppression) ; retrait sans toucher au disque ; ouverture dans l'éditeur (VS Code, Cursor, JetBrains, Visual Studio, Sublime Text, commande personnalisée) ou l'Explorateur ; projet disparu à relocaliser ; vue projet (en-tête, onglets Overview, Terminals et Settings, autres onglets annoncés), dernier onglet retenu, activité récente. Voir [docs/PROJECTS.md](./docs/PROJECTS.md) |
| Git | Détection de `git` (version 2.30 minimum, chemin réglable), exécuteur sécurisé ; file à priorités des statuts (projet affiché, visibles, favoris, reste ; démarrage étalé) ; dernier commit, remotes synchronisés. Vue Git d'un projet : modifications par section (liste ou arborescence, filtre, sélection multiple, `Espace`, `Suppr`, glisser-déposer), diff unifié ou côte à côte coloré (images, gros fichiers à la demande), zone de commit (compteur 50/72, amend, `Ctrl+Entrée`, brouillon, avertissements identité, branche protégée, secrets et gros fichiers), fetch, pull (stratégie, stash automatique), push (publication, refus expliqué, push forcé `--force-with-lease` confirmé), historique paginé et recherche, branches (création, bascule, renommage, suppression locale et distante, sélecteur `Ctrl+Maj+B`), stashes ; fetch automatique optionnel ; tableau de tous les dépôts. Voir [docs/GIT.md](./docs/GIT.md) |
| GitHub | Connexion (Device Flow ou jeton, coffre système), client REST avec cache ETag, limites et file à priorités, mode hors ligne ; classement des dépôts sur 4 niveaux (alias SSH, renommages, clones multiples) ; synchronisation vérifiée (source et date affichées) ; section GitHub : tableau de tous les dépôts, dépôt courant façon GitHub Desktop (bouton unique, co-auteurs, annulation du dernier commit, attribution, conflits, cherry-pick, revert, tags, merge, squash, rebase, comparaison, « laisser ou emporter » les modifications, `.gitignore`) ; cloner, créer, publier, forker ; onglet GitHub de la vue projet. Voir [docs/GITHUB_INTEGRATION.md](./docs/GITHUB_INTEGRATION.md) |
| Terminal | Terminaux multiples en onglets (renommage, duplication, réordonnancement, indicateurs de programme actif, de code de sortie et de sortie non lue) et en splits imbriqués (`Alt+flèches`, agrandissement), dans le panneau inférieur, la vue *Terminals* (liste groupée par projet, recherche) et l'onglet *Terminals* d'un projet (filtré) ; recherche dans la sortie (`Ctrl+F`, casse, expression régulière) ; profils globaux ou par projet (shell, arguments, dossier, variables, commande de démarrage approuvée par empreinte) et profils suggérés ; commandes enregistrées et commandes détectées dans les manifests, lancées seulement après consentement (boutons de lancement, palette), historique des exécutions ; tampon de 2 Mo par terminal rejoué après un rechargement ; disposition et terminaux restaurés au démarrage (contenu optionnel, aucune commande relancée sauf option) ; confirmation avant de fermer un terminal ou l'application quand un programme tourne ; shell par défaut et limite réglables. Ouverture dans le dossier personnel ou dans celui d'un projet (« Open in terminal ») ; chemins de fichiers de la sortie cliquables (Visual Studio Code à la ligne, sinon Explorateur) : PowerShell 7, Windows PowerShell, invite de commandes, Git Bash, distributions WSL et shell personnalisé détectés ; pseudo-terminal ConPTY dont tous les processus meurent avec le terminal ou NEXORA ; xterm.js (couleurs du thème, liens, Unicode, rendu WebGL quand il est visible) ; copier-coller avec confirmation des collages de plusieurs lignes ; police, curseur et clic droit réglables. Voir [docs/TERMINAL.md](./docs/TERMINAL.md) |
| Paquets Go des domaines | `discovery`, `git`, `git/config`, `github/remoteurl`, `projects` et `terminal` sont implémentés ; les autres sont vides, avec leurs règles de dépendances |
| Qualité | golangci-lint (dont gosec), contrôle des couches, ESLint (dont textes en dur), Prettier, tests Go et Vitest |
| CI | GitHub Actions : lint, tests, fichiers générés, build Windows, analyse de secrets ; audit hebdomadaire ; Dependabot |
| Licence | PolyForm Strict 1.0.0 ; autorisation de contribution dans `CONTRIBUTING.md` |
| Langue de l'application | Anglais par défaut, traduction française complète, changement à chaud ; contrôle `task i18n:check` et pseudo-localisation ; catalogue Go partagé |

## 2. Structure du dépôt

```
.
├── .github/                # CI, audit, Dependabot, modèles d'issues et de PR
├── assets.go               # Paquet racine : embarque frontend/dist et les traductions
├── build/                  # Configuration de build Wails (config.yml, Windows, NSIS)
├── cmd/nexora/             # Point d'entrée : composition des services, fenêtre
├── docs/                   # Documentation technique et ADR
├── frontend/
│   ├── bindings/           # Bindings TypeScript générés (versionnés, vérifiés en CI)
│   ├── public/             # theme-init.js : thème appliqué avant le premier rendu
│   ├── scripts/            # i18n-check.js (task i18n:check)
│   └── src/
│       ├── app/            # Racine, routeur, commandes du shell, styles
│       │   ├── layout/     # Shell : sidebar, barre du haut, barre de statut, panneaux
│       │   └── views/      # Tableau de bord, paramètres, vues provisoires, galerie (dev)
│       ├── features/
│       │   ├── discovery/  # Boutons de recherche et d'ajout d'un dossier, indicateur de statut
│       │   ├── projects/   # Liste (moteur, barre d'outils, grille), actions, vue projet, Ctrl+P, tags
│       │   ├── terminal/   # Gestionnaire de terminaux (instances xterm.js, onglets et splits, profils, commandes, protocole du stream)
│       │   └── search/     # Palette de commandes
│       ├── locales/en|fr/  # Traductions, un fichier par espace de noms
│       ├── mocks/          # Backend simulé (tests et mode dev:web)
│       ├── shared/commands/   # Registre des commandes
│       ├── shared/i18n/    # i18next, langue, pseudo-localisation, formats Intl
│       ├── shared/lib/     # Client IPC, événements du backend, clés de requêtes, erreurs, remontée des erreurs
│       ├── shared/settings/   # Préférences synchronisées avec le backend
│       ├── shared/shortcuts/  # Registre des raccourcis clavier
│       ├── shared/state/   # État affiché dans la barre de statut
│       ├── shared/styles/  # Tokens de design (variables CSS)
│       ├── shared/theme/   # Thème, accent, contraste, couleurs du terminal
│       ├── shared/ui/      # Composants partagés
│       └── test/           # Configuration et utilitaires de test
├── internal/
│   ├── app/                # Services liés, DTO, logs, pont d'événements, cycle de vie
│   ├── core/               # Identifiants, erreurs, bus d'événements, horloge, version
│   │   └── pathguard/      # Validation et confinement des chemins
│   ├── db/                 # Connexions SQLite, migrations, sauvegarde, requêtes, code sqlc
│   ├── discovery/          # Plan de scan, exclusions, parcours, détection, rapprochement
│   ├── git/                # Exécution de git, statut, file de rafraîchissement, diff, historique, branches, stash, opérations
│   │   └── config/         # Lecture de .git/config et HEAD sans lancer git
│   ├── github/remoteurl/   # Analyse des URL de remotes (GitHub, GitLab, Bitbucket, Azure…)
│   ├── i18n/               # Catalogue de traductions pour les textes natifs
│   ├── jobs/               # Tâches de fond (progression, annulation, pause, priorités)
│   ├── platform/           # Dossiers, système, volumes, priorité basse, attributs de fichiers, .env, fenêtre
│   ├── process/            # Exécution de programmes sans shell, arbre de processus confiné
│   ├── projects/           # Catalogue des projets, tags, activité, marqueurs, langage, monorepos
│   ├── editors/            # Éditeurs installés, ouverture d'un dossier ou d'un fichier
│   ├── github/             # Client REST, cache, limites, authentification, dépôts, alias SSH
│   ├── secrets/            # Coffre de secrets du système, masquage dans les logs
│   ├── settings/           # Registre des paramètres
│   ├── terminal/           # Shells détectés, sessions, tampon de défilement, profils, commandes, suggestions, disposition
│   ├── testutil/           # Outils de test : base temporaire, arborescences, dépôts Git réels
│   └── …                   # Paquets des domaines, vides (doc.go)
├── scripts/
│   ├── checklayers/        # Vérifie les dépendances entre paquets
│   ├── ipcsurface/         # Génère la liste des méthodes liées dans docs/SECURITY.md
│   └── tools/              # Installe sqlc et golangci-lint (versions et SHA-256 épinglés)
├── .env.example            # Variables de développement
├── .golangci.yml           # Configuration du lint Go
├── CHANGELOG.md · CONTRIBUTING.md · SECURITY.md · THIRD_PARTY_NOTICES.md
├── Documentation.md        # Ce fichier
├── go.mod / go.sum         # Module Go `github.com/AbdelRMB/NEXORA`
├── LICENSE · README.md
├── sqlc.yaml               # Configuration de sqlc
└── Taskfile.yml            # Commandes du projet
```

Espace de travail Rust de la migration ([ADR-0011](./docs/adr/0011-migration-rust-skia.md)), à côté du code Go :

```
├── Cargo.toml  Cargo.lock      # Espace de travail : membres, lints communs, profils de build
├── rust-toolchain.toml         # Rust 1.100.0 (rustfmt, clippy)
├── rustfmt.toml  clippy.toml   # Mise en forme et réglages de clippy
├── deny.toml                   # cargo-deny : licences acceptées, failles, sources, crates interdits
├── .cargo/config.toml          # Alias cargo xtask
├── crates/                     # 16 crates (nexora-core … nexora-app), rôle documenté dans leur lib.rs ; socle des phases R02 à R04 implémenté (core, platform, process, secrets, db, settings, jobs, ui, et l'application nexora-app)
├── prototypes/r01/             # Prototype jetable de la phase R01 (GPUI) et son mode de mesure --measure
└── xtask/                      # Tâches de développement en Rust
```

## 3. Architecture

- **Couches** ([ADR-0003](./docs/adr/0003-paquets-et-couches.md)) : `core` → infrastructure (`platform`, `db`, `process`, `secrets`) → domaines → `app` (services liés). Chaque `doc.go` déclare les paquets internes qu'il peut importer.
- **Racine de composition** : `cmd/nexora`. Démarrage : `.env` (build de dev uniquement) → dossiers → logs → base et migrations → paramètres → secrets, processus, tâches de fond → services → fenêtre. Le travail non nécessaire au premier affichage démarre quand la fenêtre est prête (`Runtime.Ready`). À la fermeture : annulation des tâches de fond (attente de 5 s au plus), arrêt du pont d'événements, fermeture de la base et du fichier de log. Si le démarrage échoue, une boîte d'erreur native affiche le message traduit du code d'erreur.
- **Framework desktop** : Wails v3.1.0 ([ADR-0002](./docs/adr/0002-wails-v3.md)), barre de titre native ([ADR-0005](./docs/adr/0005-barre-de-titre.md)), WebView2.
- **Fenêtre** : 1280 × 800 au premier lancement, minimum 1024 × 640. Taille, position et état maximisé sont enregistrés à la fermeture et restaurés au lancement ; si l'écran d'origine n'est plus branché, la fenêtre est recentrée sur l'écran principal.
- **Instance unique** : lancer l'application une seconde fois met la première au premier plan.
- **Frontend** : React 19, TypeScript 6 strict, Vite 8, Tailwind CSS 4, TanStack Query et Router, Zustand, Radix UI, Lucide, cmdk, dnd-kit, react-resizable-panels, TanStack Virtual, i18next (format ICU). zod est installé pour les phases suivantes.
- **Flux IPC** : composant → `shared/lib/ipc.ts` → bindings générés → service Go. Les erreurs sont converties en `AppError` (code, paramètres, `retryable`) ; seules les erreurs `retryable` sont relancées (3 fois au plus).
- **Flux des événements** : paquet Go → bus (`core.Bus`) → pont (`app.Bridge`, liste blanche) → Wails → `shared/lib/events.ts`, qui met à jour ou invalide les requêtes concernées.

### Cœur (backend)

| Composant | Paquet | Rôle |
|---|---|---|
| Identifiants | `core` | `core.ID` : UUIDv7 (ordonné dans le temps), stocké en `TEXT`, sérialisé en chaîne |
| Erreurs | `core` | `core.AppError` : code stable, paramètres, `Retryable`, cause (jamais envoyée au frontend). `core.E(code, cause, "clé", "valeur"…)`, `core.CodeOf(err)` ; une erreur non typée devient `INTERNAL` |
| Bus d'événements | `core` | `Publish` ne bloque jamais : si la file d'un abonné (256 par défaut) est pleine, ses événements les plus anciens sont abandonnés et il reçoit `core.busLagged` pour se resynchroniser |
| Horloge | `core` | `core.Clock` injectée (`SystemClock`, `FakeClock` pour les tests) ; dates stockées en millisecondes UTC |
| Chemins | `core/pathguard` | `Clean` refuse les chemins relatifs, les octets NUL, les espaces de noms de périphériques (`\\.\`, `\\?\`), les noms réservés (`CON`, `NUL`, `COM1`…), les flux NTFS (`fichier:flux`) et les noms finissant par un espace ou un point. `Guard` résout les liens puis vérifie que la cible reste dans une racine autorisée ; `Join` refuse les composants `..`. Clé de comparaison insensible à la casse sous Windows et macOS |
| Plateforme | `platform` | Version du système (build Windows, ConPTY à partir de 17763), volumes (type, système de fichiers, étiquette, espace), disque SSD ou non (pénalité de déplacement), exécution à priorité CPU et E/S basse sur un thread dédié, attributs de fichiers lus sans ouvrir le fichier (fichiers à la demande OneDrive), y compris depuis une liste de dossier (`EntryAttributes`), identifiant unique de fichier (volume et index), langue de l'utilisateur, `Reveal` (montre un élément dans l'Explorateur, par `SHOpenFolderAndSelectItems`), `CurrentActivity` (secteur ou batterie, temps depuis la dernière saisie), `CPUSampler` (charge des processeurs) |
| Découverte | `discovery` | `BuildPlan` (racines et concurrence par volume), `Matcher` (exclusions), parcours parallèle (`walker`, [ADR-0006](./docs/adr/0006-walker-maison.md)), détection, rapprochement par lots, `Service.Run` (un seul scan à la fois). Détail : [docs/DISCOVERY.md](./docs/DISCOVERY.md). Exclusions personnalisées (dossier, nom, glob, portée) et règles par défaut désactivables ; vérification des projets connus toutes les 15 min ; surveillance en direct des dépôts favoris et ouverts récemment ; scan complet planifié pendant l'inactivité, pause sur batterie, ralentissement quand l'ordinateur est occupé ; scan ciblé d'un disque ou d'un dossier ; délai de lecture des lecteurs réseau et arrêt propre si un disque disparaît ; sous-modules, monorepos, langage principal par échantillon ; page *Settings › Projects* |
| Git | `git` | `Detect` : `git` trouvé dans le `PATH` ou chemin du paramètre `git.path`, version lue par `git --version` (2.30 minimum, sinon `GIT_NOT_INSTALLED` ou `GIT_VERSION_UNSUPPORTED`), résultat gardé jusqu'au changement du paramètre. Exécuteur : uniquement par `process.Runner` (catégorie `git`, 4 à la fois), arguments `--no-pager -c core.quotepath=false -c color.ui=false`, `--no-optional-locks` et `GIT_OPTIONAL_LOCKS=0` pour les lectures, `-C <dossier>` (validé par `pathguard`), `--` avant les chemins, `ValidateRef` (règles de `git check-ref-format`, refus d'un `-` initial), `GIT_TERMINAL_PROMPT=0`, `GIT_ASKPASS` et `SSH_ASKPASS` vides, `SSH_ASKPASS_REQUIRE=never` (aucune demande d'identifiants, même par un `askpass` hérité), `LC_ALL=C`, `GCM_INTERACTIVE=never` pour les lectures ; délais de 30 s (lecture) et 5 min (réseau) ; erreurs reconnues dans stderr converties en codes. `Status` : `git status --porcelain=v2 --branch -z --untracked-files=all --ignore-submodules=dirty`, analysé par `ParseStatus` (branche, commit, HEAD détaché, dépôt sans commit, upstream, avance et retard, fichiers indexés, modifiés, renommés, en conflit, non suivis, sous-modules). `Statuses` enregistre le résultat (ou le code d'erreur) et le dernier commit (relu quand HEAD bouge) dans `git_repositories` et publie `git.statusChanged`. `Queue` : file à priorités (actif, visible, favori, reste), 4 lectures à la fois, demandes dédoublonnées, priorité basse étalée (150 ms). Écritures sérialisées par dépôt, `index.lock` détecté (`GIT_LOCKED`), `GIT_LITERAL_PATHSPECS` et chemins par l'entrée standard, identifiants des URL masqués. Lectures : `ReadState` (opération en cours par `rev-parse --git-path`, date du dernier fetch), `ReadIdentity`, `Remotes`, `ReadSize`, `Log` (pages de 500, recherche, `--follow`), `Show`, `FileDiff` et `CommitDiff` (`ParsePatch` : hunks, renommages, modes, binaires), `FileVersions` (images), `Branches` (`for-each-ref`), `Stashes`. Écritures : `Stage`, `StageAll`, `Unstage`, `Commit` (`-F -`), `Discard` (corbeille pour les non suivis), `SetIdentity`, `Fetch`, `Pull` (`ff-only`, `rebase`, `merge`, `--autostash`), `Push` (`--set-upstream`, `--force-with-lease`, `--follow-tags`), `Switch`, `SwitchRemote`, `CreateBranch`, `DeleteBranch` (commits perdus comptés), `DeleteRemoteBranch`, `RenameBranch`, `StashPush`, `StashApply`, `StashDrop`. Détail : [docs/GIT.md](./docs/GIT.md), [ADR-0007](./docs/adr/0007-git-cli-uniquement.md) |
| Projets | `projects` | `Repository` : `List(filter)` (texte, statuts, tags, langages, technologies, favoris, volume, remote GitHub, états Git ; favoris d'abord puis par nom ; pages de 1 000 au plus avec le total ; sous-modules non listés), `Get`, `Create`, `Update` (nom affiché, description, notes courtes, éditeur, couleur, icône, validés), `SetFavorite`, `SetStatus`, `Remove` (retire du catalogue sans toucher au dossier) ; tags (`ListTags`, `CreateTag` sans doublon de casse, `UpdateTag`, `DeleteTag`, `MergeTags`, `TagProjects`) ; activité (`RecordActivity`, `ListActivity`, `PurgeActivity` après 90 jours, `MarkOpened`). `MainLanguage`, `SampleLanguage` (langage et dernière modification), `DetectWorkspace` |
| Éditeurs | `editors` | `Detect` (VS Code, Cursor, IDE JetBrains, Visual Studio, Sublime Text, commande personnalisée), `ParseCustom` (`.exe` absolu, variables `{path}`, `{file}`, `{line}`, `{column}`), `Command` (arguments selon l'éditeur), `Open` (programme détaché, sans shell), `Pick` |
| Configuration Git | `git/config` | `Parse` (syntaxe INI de Git : sous-sections, guillemets, échappements, continuation, 1 Mo au plus), `Remotes` (avec `insteadOf` et `pushInsteadOf`), `ParseHead`, `ParseGitFile` |
| URL de remotes | `github/remoteurl` | `Parse` : https, ssh, git, forme `user@hôte:chemin`, chemins locaux ; hébergeur, propriétaire, nom ; identifiants retirés de l'URL conservée |
| Processus | `process` | `Runner.Run` : programme résolu en chemin absolu (refus d'un programme trouvé seulement dans le dossier courant), arguments séparés sans shell, aucune fenêtre console, délai (2 min par défaut), sortie limitée (16 Mo par flux), lecture ligne par ligne, décodage UTF-8 ou UTF-16LE, environnement hérité ou minimal. Sous Windows, le programme démarre suspendu dans un Job Object : l'annulation et la fin du programme tuent tout son arbre. Limites de concurrence par catégorie (`git` : 4, `tools` : 2). `StartPTY` : programme dans une pseudo-console ConPTY, démarré suspendu dans un Job Object `KILL_ON_JOB_CLOSE` ; fermeture : `CTRL_CLOSE_EVENT`, puis arbre tué après 2 s ([ADR-0010](./docs/adr/0010-pty-et-transport-du-terminal.md)). `Launch` : programme détaché (éditeur), chemin absolu d'un `.exe` uniquement (`.bat` et `.cmd` refusés), sans console ni Job Object, sans attente. `Descendants(pid)` : processus descendants d'un programme (instantané Toolhelp32 sous Windows, sans la console `conhost.exe`), en lecture seule |
| Terminal | `terminal` | `Detector` (shells installés), `Manager` (sessions, limite réglable de 50 par défaut, toutes fermées à l'arrêt ; `Open` avec profil, dossier, variables, titre, commande de démarrage ou commande à exécuter ; `Busy`), `Session` (titre, projet, profil ; lecture par blocs de 32 Ko, regroupement de la sortie continue, contrôle de flux par accusés de réception ; tampon circulaire de 2 Mo rejoué à une nouvelle vue ; programme actif lu par `process.Descendants`), `Store` (profils, commandes enregistrées, approbations par empreinte SHA-256, historique, disposition), `SuggestCommands` · `SuggestProfiles` (manifests du projet, lecture seule), `Manager.Serve` (protocole du stream `terminal`, trame `r` pour rejouer le tampon), `Manager.OpenPath` (chemin cliqué : Visual Studio Code ou Explorateur). Détail : [docs/TERMINAL.md](./docs/TERMINAL.md) |
| Cœur Rust (migration) | `crates/nexora-core` | `AppError` et `ErrorCode` (les 69 codes de la version Go, même texte ; la cause n'est jamais sérialisée ; un test compare les deux listes), `Id` (UUIDv7, validé à la lecture), `Clock` (`SystemClock`, `FakeClock`), `Bus` (publication jamais bloquante, file bornée par abonné, événement `core.busLagged` en cas de retard, charges utiles typées, désabonnement à la destruction). `pathguard` : `clean` (chemin absolu, octet nul, longueur, chemins de périphérique, noms réservés, caractères interdits et flux alternatifs sous Windows), `key` et `within` (comparaison insensible à la casse sous Windows), `Guard` (`resolve`, `resolve_new`, `join` : liens et jonctions résolus, sortie de la racine refusée), `long_path`. `crates/nexora-platform` : création de jonctions pour les tests. Pas encore utilisé par l'application |
| Plateforme Rust (migration) | `crates/nexora-platform` | Seul crate où `unsafe` est permis : version de Windows, volumes et SSD, attributs de fichiers sans les ouvrir (fichiers OneDrive à la demande reconnus), identifiant de fichier, priorité basse, dossiers de l'application (`%APPDATA%\NEXORA`, `%LOCALAPPDATA%\NEXORA`, ou `NEXORA_DATA_DIR`), instance unique (une deuxième ouverture réveille la première), Explorateur, Corbeille, source d'alimentation, inactivité de l'utilisateur et charge des processeurs, Credential Manager, Job Objects, liste des processus descendants, `.env` lu seulement dans les builds de développement. Pas encore utilisé par l'application |
| Processus Rust (migration) | `crates/nexora-process` | `Runner` : programme résolu en chemin absolu (jamais dans le dossier courant ; `.bat` et `.cmd` refusés), arguments séparés sans shell, sans console, démarrage suspendu dans un Job Object qui tue tout l'arbre à l'annulation, au délai (2 min par défaut) ou à la fin, sortie limitée à 16 Mo par flux, lecture ligne par ligne, UTF-16, environnement minimal, limites par catégorie, annulation ; `launch` pour un programme détaché (`.exe` seulement) |
| Secrets Rust (migration) | `crates/nexora-secrets` | `Secret` (jamais affiché), magasin dans le Credential Manager au même format que la version Go (`NEXORA:<référence>`, index `nexora:index`), refus d'écrire en clair si le coffre est indisponible, masquage des jetons et identifiants dans les logs |
| Base de données Rust (migration) | `crates/nexora-db` | SQLite intégré au binaire (`rusqlite`) : une connexion d'écriture (`BEGIN IMMEDIATE`, annulation sur erreur ou panique), connexions de lecture en `query_only` ouvertes à la demande ; WAL, clés étrangères, `busy_timeout` 5 s, `synchronous=NORMAL`. Migrations compatibles goose : mêmes fichiers (`internal/db/migrations`, lus sur place tant que la version Go existe) et même table `goose_db_version`, sauvegarde `VACUUM INTO` avant toute migration, refus d'une base plus récente (`DB_NEWER_THAN_APP`). Une fonction par requête de `internal/db/queries` (122, SQL identique). Erreurs SQLite converties en codes. Sauvegardes quotidiennes, manuelles, restauration au démarrage suivant (`restore.json`), vérification d'intégrité. Une base produite par la version Go (`tests/fixtures/go-v11.db`) s'ouvre sans migration et se lit sans perte. Pas encore utilisé par l'application |
| Interface Rust (migration) | `crates/nexora-ui`, `crates/nexora-app` | `nexora.exe` (version Rust) : instance unique, base et paramètres prêts avant la fenêtre, fenêtre GPUI (Direct3D 11) aux couleurs du thème, taille et position enregistrées dans le même `window.json` que la version Go. `nexora-ui` : tokens du thème (clair, sombre, accent, contrastes AA testés), polices Inter et JetBrains Mono embarquées, registre de raccourcis de la version Go (portées, accords, touches physiques AZERTY/QWERTY), pont entre le bus d'événements et les vues, chargements en arrière-plan, champ de texte relié à l'IME et au presse-papiers, sur une ligne ou plusieurs (retour à la ligne automatique, défilement qui suit le curseur), ou masqué pour un secret (un `*` par octet, jamais copié, valeur absente de l'arbre d'accessibilité), glisser-déposer (fichiers filtrés par pathguard), couches superposées, navigation au clavier par Tab (dans l'ordre des éléments, et limitée au dialogue ouvert), animations réductibles, listes, grilles et arbres virtualisés, dessin sur `canvas`, fenêtres secondaires, rôle et nom d'accessibilité sur chaque élément, aides de test sans fenêtre (arbre d'accessibilité, clics, frappes, touches appuyées puis relâchées). Le shell est décrit à la ligne « Shell Rust (migration) » |
| Traductions Rust (migration) | `crates/nexora-i18n`, `crates/nexora-ui` (`i18n`) | Catalogues Fluent embarqués (`crates/nexora-i18n/locales/<langue>/<espace>.ftl`, 12 espaces de noms, anglais et français), produits par `cargo xtask i18n-convert` à partir des catalogues ICU de la version Go : clé `espace:a.b.c` → message `espace-a-b-c` ; pluriels (valeurs exactes avant les catégories), sélections, `#` et guillemets ICU convertis ; arguments vérifiés identiques après conversion. Un texte visible est un `Text` : un `Msg` (clé et arguments, écrit avec `msg!`) ou une donnée affichée telle quelle (`Text::data`). Repli sur l'anglais, puis sur la clé. Une erreur d'application devient `common-errors-<CODE>` avec ses paramètres (`Msg::error`). Nombres groupés pour la langue (`1,234.5`, `1 234,5`), aussi dans les messages ; tailles (base 1024, `kB` / `ko`), durées, temps relatifs (« yesterday », « avant-hier »), dates et heures dans le fuseau local, comme `Intl` dans la version Go. Pseudo-localisation `en-XA`. Langue du paramètre `general.language` (`system` suit Windows) changée sans redémarrage. Boîte d'erreur traduite (langue de Windows) quand l'application ne peut pas démarrer |
| Composants Rust (migration) | `crates/nexora-widgets` | Composants de l'interface native (phase R05) : 95 icônes Lucide embarquées (`IconName`, chargées par `Assets`), icône tournante ; boutons (principal, secondaire, discret, danger ; trois tailles ; chargement, désactivé, enfoncé) et boutons-icônes avec info-bulle et raccourci ; touches de clavier (`Kbd`, noms traduits) ; case à cocher, interrupteur, groupe de boutons radio et contrôle segmenté (flèches) ; champ avec libellé, description et erreur ; champ de texte, champ masqué (`TextField::masked`), zone de texte multiligne (Entrée passe à la ligne, Ctrl+Entrée valide), recherche (Échap vide le champ), nombre (bornes, pas, flèches) ; liste déroulante (clavier, recherche par lettre) ; indicateur de chargement, squelette, barre de progression, badge, étiquette, pastille d'état, état vide, état d'erreur avec nouvel essai, bandeau hors ligne ; dialogue modal et confirmation d'opération irréversible (conséquences, texte à saisir, Annuler par défaut) ; menu déroulant et contextuel (flèches, Début, Fin, lettre, Échap) ; notifications (succès et information 5 s, erreurs et progression persistantes, 4 au plus), affichées par la fenêtre ; onglets (flèches, Début, Fin) et barre d'onglets d'éditeur (fermeture par bouton, clic du milieu ou Suppr ; réordonnés par glisser ou Ctrl+Maj+flèches) ; en-tête de vue ; barres de défilement fines (glisser, clic sur la piste) ; panneaux redimensionnables et repliables (séparateur glissé ou déplacé aux flèches, Entrée replie) ; arbre virtualisé (enfants chargés à l'ouverture, erreur de chargement signalée, navigation complète au clavier) ; liste de données virtualisée (tri naturel par colonne, sélection multiple au clic avec Ctrl ou Maj et au clavier, Ctrl+A, colonnes redimensionnables, regroupement, menu de ligne au clic droit ou par la touche Menu, Entrée ou double clic pour ouvrir) ; temps relatif (« 3 minutes ago ») rafraîchi toutes les 30 secondes tant qu'il est affiché, date complète en info-bulle ; bloc de code coloré en arrière-plan (grammaires `syntect` chargées au premier usage, couleurs du thème, texte brut au-delà de 256 Ko ou pour un langage inconnu ; TypeScript, JSX et TSX colorés comme JavaScript), numéros de ligne, bouton de copie ; Markdown dessiné en éléments natifs (titres, paragraphes, gras, italique, barré, code, listes, citations, tableaux, cases à cocher), assaini : HTML brut ignoré, images remplacées par leur texte alternatif, seuls les liens `http`, `https` et `mailto` sont suivis ; logos des technologies (23 logos Simple Icons, icône générique de fichier de code ou de boîte sinon, nom de la technologie comme nom accessible sur demande). Chaque composant a un rôle et un nom d'accessibilité ; tests sans fenêtre (rôles, noms, clavier, pseudo-langue). Galerie de développement (`crates/nexora-widgets/examples/gallery.rs`, lancée par `cargo xtask gallery`) : tous les composants sur une page, thème clair ou sombre et langue (anglais, français, pseudo-langue) changés à chaud ; les captures de contrôle se font à la main depuis cette galerie, aucun outil de capture automatique de GPUI ne fonctionnant sous Windows |
| Shell Rust (migration) | `crates/nexora-app` (`shell`, `chrome`, `nav`, `layout`, `commands`, `dialogs`, `jobs`, `views`) | Disposition de la version Go : barre du haut (espace de travail par défaut, fil d'Ariane, bouton de la palette, boutons des panneaux), barre latérale (entrées réordonnées par glisser-déposer ou par les flèches sur leur poignée, masquées par un interrupteur ou le menu contextuel ; Paramètres jamais masqués ; réduite à ses icônes avec infobulles en dessous de 80 px), zone centrale avec fondu entre les vues, panneau inférieur (terminaux, pas encore portés) et panneau de détails, barre de statut (projet actif, recherche des projets en cours avec le nombre de dépôts GitHub trouvés ou « à jour », ouvre la vue Projets ; accord de raccourci en cours). Panneaux redimensionnables et repliables ; disposition et dernière route enregistrées dans `layout.json`, relues au démarrage (fichier absent ou endommagé : disposition par défaut). Routeur typé (`Route`) avec historique (Alt+←, Alt+→, 50 routes gardées). Palette de commandes (Ctrl+K) : recherche approximative (`nucleo`) sans casse ni accents, commandes groupées, flèches, Entrée, Échap. Liste des raccourcis par portée (Ctrl+/). Raccourcis par défaut de la version Go (Ctrl+B, Ctrl+J, Ctrl+Alt+B, Ctrl+1 à Ctrl+6, Ctrl+,) et commandes de thème. Tableau de bord : premiers pas (palette, raccourcis, barre latérale) et informations sur la version (version, commit donné à la compilation par `NEXORA_COMMIT`, sinon `unknown`, plateforme). Paramètres (sections Général, Apparence et Projets, avec navigation entre sections) : langue (système, English, Français, pseudo-langue en build de développement), sauvegardes (créer, lister, restaurer après confirmation en redémarrant l'application avec `--after-pid`, ouvrir le dossier, sauvegarde quotidienne et nombre gardé, bornes lues dans la définition du réglage), à propos (version, dossiers des données et des journaux), thème, couleur d'accent (six préréglages ou `#rrggbb`), réduction des animations, aperçu des couleurs du terminal ; chaque contrôle enregistre le réglage immédiatement. Travail périodique (planificateur de `nexora-jobs`) : sauvegarde quotidienne vérifiée toutes les heures (5 minutes après le démarrage la première fois) et vérification d'intégrité de la base toutes les 24 heures (2 minutes après le démarrage, aussitôt après une restauration) ; une base endommagée publie `app.databaseDamaged`, affiché en message d'erreur persistant. Tâches de fond dans la barre de statut (nombre, fenêtre avec progression, pause, reprise, annulation ; masquées quand aucune ne tourne). Une liste qui ne se charge pas affiche l'erreur avec un bouton Réessayer, sans bloquer le reste de la vue. Les modules non portés affichent « pas encore disponible » ; seules les commandes des modules existants sont proposées |
| Vue Projets Rust (migration) | `crates/nexora-app` (`projects`, `views/projects`) | Liste native de tout le catalogue (GitHub et dossiers ajoutés), relue après chaque lot de la découverte, ouverture ou action : recherche floue (nom, chemin, tags, description) aux caractères trouvés surlignés, vues par statut (projets, disparus, archivés, masqués), filtres combinables (favoris, ouverts depuis 7 jours, GitHub, état Git, tags, langages, disques), tris (nom, ouverture, modification, découverte, langage, état Git ; meilleure correspondance puis favoris d'abord), regroupements (langage, tag, disque, dossier parent, propriétaire GitHub, statut), liste à colonnes ou cartes, vues enregistrées ; disposition, filtres, tri, regroupement et vues gardés dans `projects-list.json` (sans le texte cherché). Sélection multiple et actions groupées ; menu d'un ou plusieurs projets (clic droit, bouton ⋯) : éditeur, Explorateur, favori, tags (dont création d'un tag), restaurer, archiver, masquer, exclure des scans, retirer (confirmation, case « ne plus les détecter »), supprimer vers la Corbeille (nom à taper), relocaliser un projet disparu ; `F` (favori), `Entrée` ou double-clic (vue projet), `Ctrl+Entrée` (éditeur) ; Rafraîchir lance un scan, Ajouter un dossier le scanne. Ouverture : éditeur du projet sinon par défaut (`EDITOR_NOT_FOUND`), dossier existant exigé (`PATH_NOT_FOUND`), dernière ouverture enregistrée, événement `projects.opened` ; `projects.catalogueChanged` après une action. Pas encore : terminal (R11) |
| Vue projet Rust (migration) | `crates/nexora-app` (`views/projects/project`, `nav`) | Route `/projects/<id>` et `/projects/<id>/<onglet>` (`files`, `git`, `github`, `terminals`, `tasks`, `notes`, `settings`) ; dernier onglet de chaque projet gardé dans `project-tabs.json` et rouvert. En-tête : langage, nom, favori, statut, dépôt GitHub, chemin (copiable), branche, éditeur, Explorateur, menu du projet. *Overview* : description et notes, technologies et modules, Git (branche, état, avance et retard), GitHub (ouverture du dépôt dans le navigateur), activité récente (20 dernières). *Settings* : nom affiché, description, notes courtes, éditeur (liste des éditeurs détectés), couleur, enregistrés ensemble ou annulés ; tags (ajout, création, retrait) ; statut (actif, archivé, masqué ; disparu affiché seul) ; retrait de NEXORA. *Git* (`views/git`) : en-tête avec la branche (ouvre les branches, aussi par `Ctrl+Shift+B`), l'avance et le retard sur la branche suivie, la date du dernier fetch, Fetch, Pull (stash automatique proposé quand des modifications gênent), Push (« Pull, puis push » proposé quand il est refusé), Publish d'une branche sans upstream, push avec les tags et force push (`--force-with-lease`, nom de la branche à taper) ; bandeaux d'opération en cours, de grand dépôt, de liste tronquée et de modifications laissées sur la branche (restaurer ou abandonner). *Changes* : fichiers par section (conflits, indexés, modifiés, non suivis), en liste ou en arbre (dossiers repliables, chaînes de dossiers réunies), filtre par nom, stage et unstage par fichier, par section ou de tout, annulation confirmée (copie gardée, fichiers non suivis à la Corbeille) ; diff unifié ou côte à côte coloré, mots modifiés surlignés (`imara-diff`, lignes de 1 000 caractères au plus), espaces ignorés au choix, gros diff chargé sur demande, deux versions d'une image, historique du fichier. Zone de commit : auteur (identité locale ou globale réglable dans un dialogue), titre (conseil à 50 caractères, limite à 72), description, amend, `Ctrl+Enter`, confirmation sur une branche protégée ou avec des fichiers probablement secrets ou volumineux, sortie de git en cas d'échec, brouillon gardé par projet dans `commit-drafts.json`. *History* : commits par pages de 100 (cette branche ou toutes, un fichier), recherche, fichiers et diff du commit choisi, hash copiable. *Branches* : locales et distantes, recherche, checkout (modifications laissées sur la branche dans un stash ou emportées), création, renommage, suppression confirmée (seconde confirmation si des commits seraient perdus), suppression sur le remote (nom à taper). *Stashes* : création (message, fichiers non suivis, seulement l'index), application, `pop`, suppression confirmée, diff de l'entrée choisie. Autres onglets annoncés (modules à venir). Projet inconnu : « Projet introuvable » |
| Dépôts Git Rust (migration) | `crates/nexora-app` (`views/git/repositories`, `nav`, `commands`) | Route `/projects/git`, ouverte par le bouton « Git repositories » de la vue Projets ou la commande « Show every Git repository » de la palette. Tableau des dépôts avec un arbre de travail présents sur le disque (dépôts nus, disparus et volumes absents écartés) : nom et chemin, branche, modifications, avance et retard (ou « No upstream »), dernier commit ; tri par colonne (dernier commit d'abord), recherche sur le nom et le chemin, filtres cumulables (modifiés, non poussés ou jamais publiés, en retard, en conflit, `HEAD` détachée) ; statut des 200 premières lignes demandé en priorité ; sélection multiple et fetch de la sélection en tâche de fond `git.fetchMany` ; Entrée ou double clic ouvre l'onglet Git du projet ; tableau relu quand le catalogue ou un statut change |
| Paramètres Projets Rust (migration) | `crates/nexora-app` (`views/settings_projects`, `discovery_status`) | Route `/settings/projects`. Recherche : mode (tout l'ordinateur ou dossiers choisis) ; disques avec type, espace libre, absence, inclusion et recherche immédiate ; dossiers choisis (ajout par sélecteur, retrait, recherche immédiate). Exclusions : ajout (dossier, nom, fin de chemin, motif), limitée à un dossier ou partout ; retrait ; test d'un chemin ; exclusions par défaut dépliables, désactivables (confirmation pour les dossiers système). Projets masqués : liste avec date, réaffichage. Travail en arrière-plan : intervalle de vérification, dépôts suivis en direct, intervalle de nouvelle recherche, conditions (inactivité, secteur, batterie, charge). Options : dépôts imbriqués, liens, sous-modules, dépôts nus, lectures simultanées, profondeur ; réinitialisation des réglages de recherche après confirmation |
| Projets Rust (migration) | `crates/nexora-projects` | Catalogue des projets, comme la version Go : liste filtrée (texte sur le nom, le nom affiché, le chemin, la description et les tags ; statuts, actif, disparu et volume indisponible par défaut ; favoris, tags, langages, technologies, volume, GitHub, états Git) et paginée (1 000 au plus), favoris en tête puis par nom ; ajout d'un dossier existant (chemin validé par `pathguard`, racine de disque refusée, doublon `CONFLICT`) ; métadonnées validées (nom affiché, description, notes, éditeur, couleur `#rrggbb`, icône) ; favori ; statuts choisis par l'utilisateur (actif, archivé, masqué) ; retrait du catalogue sans toucher au dossier ; tags (création sans doublon de casse, renommage, `TAG_NAME_TAKEN`, fusion, suppression, ajout et retrait par lots de 1 000) ; activité récente (ouverture, terminal, commit ; 90 jours). Ce qu'un dossier révèle : marqueurs (fichiers forts et faibles, frameworks lus dans `package.json` d'1 Mio au plus), monorepos (pnpm, npm, `go.work`, Cargo, Gradle ; motifs développés, chemins sortant du projet ignorés, 500 modules au plus), langage principal estimé sur un échantillon de noms de fichiers (5 000 fichiers, profondeur 6, dossiers cachés, de dépendances et du `.gitignore` racine exclus, aucun fichier ouvert) pondéré par les marqueurs. Éditeurs installés détectés (VS Code, Cursor, IDE JetBrains installés seuls ou par la Toolbox, version la plus récente d'abord, Visual Studio, Sublime Text) et ligne de commande personnalisée (`.exe` absolu, découpée selon les règles de Windows, `{path}`, `{file}`, `{line}`, `{column}`, 1 024 caractères au plus) ; ouverture d'un dossier ou d'un fichier à une position, chemins absolus passés en arguments séparés, sans shell |
| Git Rust (migration) | `crates/nexora-git` (`config`, `remote_url`, `exec`, `status`, `refresh`, `queue`, `ops`, `branch`, `stash`, `log`, `diff`, `patch`, `repo`, `safety`, `desktop`) | Lecture sans lancer `git`, pour la découverte, comme la version Go : fichiers de configuration (1 Mio au plus ; sections, sous-sections, ancienne forme `[section.sub]`, guillemets, échappements, continuations de ligne, commentaires, booléens sans valeur ; remotes avec `insteadOf` et `pushInsteadOf` appliqués au préfixe le plus long, branches, `include`, dépôt nu), `HEAD` (branche ou commit SHA-1 ou SHA-256), fichier `.git` des worktrees et sous-modules. URL de remote sous toutes les formes de Git (https, http, git, ssh, git+ssh, forme scp, chemins locaux) : fournisseur (GitHub, GitHub Enterprise reconnu mais non pris en charge, GitLab, Bitbucket, Azure DevOps, autre, local), propriétaire, nom, clé `hôte/propriétaire/nom` en minuscules ; identifiants HTTP jamais gardés, mot de passe SSH retiré. Exécution de `git` comme la version Go : détection du programme (celui du `PATH` ou un chemin absolu choisi, gardée jusqu'à réinitialisation) et version minimale 2.30 (`GIT_NOT_INSTALLED`, `GIT_VERSION_UNSUPPORTED`) ; aucun shell, `--no-pager`, `core.quotepath=false`, `color.ui=false`, `-C` vers le dossier validé par `pathguard`, `--no-optional-locks` pour les lectures, chemins de l'utilisateur après `--` et lus littéralement ; environnement sans aucune invite d'identifiants (`GIT_TERMINAL_PROMPT=0`, `GIT_ASKPASS` et `SSH_ASKPASS` vides, `GCM_INTERACTIVE` à `never` hors réseau), messages en anglais (`LC_ALL=C`) ; 30 s pour une commande locale, 5 min pour le réseau ; messages de git traduits en codes stables (`GIT_NOT_A_REPO`, `GIT_DUBIOUS_OWNERSHIP`, `GIT_LOCKED`, `GIT_CONFLICT`, `GIT_AUTH_REQUIRED`, `GIT_NON_FAST_FORWARD`, `GIT_NETWORK`, `GIT_DIRTY`, `GIT_NOTHING_TO_COMMIT`, `GIT_IDENTITY_MISSING`, `GIT_NO_UPSTREAM`, `GIT_DIVERGED`, sinon `GIT_FAILED`) avec la sortie (4 000 octets au plus, identifiants des URL masqués) ; écritures d'un même dépôt l'une après l'autre, `GIT_LOCKED` si `index.lock` existe déjà ; noms de références validés selon `git check-ref-format`. Statut porcelaine v2 (`-z`, fichiers non suivis listés, sous-modules modifiés ignorés) : branche, commit, détaché, sans commit, branche suivie, avance et retard, entrées (modifiée, renommée, copiée, en conflit, non suivie, ignorée ; côtés indexé et non indexé ; sous-modules), compteurs ; dernier commit de `HEAD`. Résumé du statut enregistré dans `git_repositories` (ou le code d'erreur), dernier commit relu seulement quand `HEAD` a bougé, événement `git.statusChanged` par lots de 25 ; rafraîchissement de tous les dépôts, 4 à la fois par défaut ; file de lecture en arrière-plan par priorité (projet affiché, visibles, favoris, autres espacés de 150 ms), demandes en double fusionnées, dépôt redemandé pendant sa lecture relu ensuite, annonces groupées toutes les 300 ms. Opérations : ajout et retrait de l'index (chemins littéraux passés sur l'entrée standard, 10 000 au plus ; sans commit, retrait par `rm --cached`), commit et amend (message sur l'entrée standard, 64 Kio au plus, hooks et signature selon la configuration), annulation des modifications suivies et envoi des fichiers non suivis à la Corbeille (suppression définitive seulement sur demande quand il n'y a pas de Corbeille ; le dépôt lui-même jamais supprimé ; copie préalable des fichiers suivis, 64 Mio au plus), fetch (`--prune`, tous les remotes ou un seul), pull (avance rapide, rebase ou merge, `--autostash`), push (`--set-upstream`, `--force-with-lease`, `--follow-tags`), progression de git transmise sans identifiants. Branches locales et distantes (avance, retard, branche suivie disparue), changement de branche, création d'une branche locale qui suit une branche distante, création, renommage (`GIT_BRANCH_EXISTS`), suppression (`GIT_BRANCH_NOT_MERGED` avec le nombre de commits qui seraient perdus, sauf forçage), suppression sur le remote. Stashes : création (message, fichiers non suivis, seulement l'index ; `GIT_NOTHING_TO_COMMIT`), liste (500 au plus), diff, application, `pop`, suppression. Historique par pages (500 commits au plus, une référence, toutes les branches, un fichier avec ses renommages) et recherche dans les messages et les auteurs sans casse, ou par hash. Diffs : fichier non indexé, indexé ou non suivi, espaces ignorés au choix, diff de plus d'1 Mio lu seulement sur demande ; fichiers d'un commit comparés au premier parent ; deux versions d'une image (10 Mio au plus) ; patch unifié lu sans jamais échouer (chemins entre guillemets, renommages, copies, modes, fichiers binaires, absence de fin de ligne). Opération en cours (merge, rebase, cherry-pick, revert, bisect), date du dernier fetch, identité (`user.name`, `user.email`, écriture locale ou globale validée), remotes, taille (fichiers suivis, objets ; grand dépôt à 50 000 fichiers ou 2 Gio). Avertissements avant un commit : fichier indexé probablement secret (`.env`, clés privées, certificats, jetons de gestionnaires de paquets) ou de 5 Mio et plus. Analyseurs testés sur les sorties enregistrées de la version Go et par tests aléatoires. Dans l'application (`crates/nexora-app`, `git`) : opérations de modification suivies d'une nouvelle lecture du statut et de l'événement `git.operationCompleted` (opération et code d'erreur) ; commit annoncé par `git.commitCreated` (hash, première ligne de 200 octets au plus) et ajouté à l'activité du projet ; annulation avec une copie des fichiers suivis dans `<données>/discarded/<heure UTC>` ; fetch, pull (stratégie du réglage `git.pullStrategy`), push et suppression d'une branche distante en tâches de fond `git.<opération>` (priorité haute, annulables, lignes de progression de git) ; remotes signalés par git enregistrés après un fetch ; fetch de plusieurs dépôts (500 au plus) en tâche `git.fetchMany`, quatre à la fois ; lecture de tous les statuts en tâche `git.status` ; détails d'un dépôt (statut limité à 5 000 chemins, opération en cours, dernier fetch, dernier commit, identité, remotes, branche protégée selon `git.protectedBranches`, taille gardée 10 minutes) ; changement de branche qui peut laisser les modifications dans un stash `NEXORA: changes left on <branche>` ; aperçu limité aux images (PNG, JPEG, GIF, WebP, BMP, ICO). Au démarrage : file de lecture des statuts (tous les dépôts, puis ceux demandés par les vues), statut relu quand un dépôt surveillé change, réglage `git.path` suivi, fetch automatique des favoris et des dépôts récents (50 au plus) quand `git.autoFetch` est activé, selon `git.autoFetchInterval` (5 minutes au moins). Actions d'un client façon GitHub Desktop : clone (URL `https://`, `ssh://` ou `user@host:path` seulement, dossier qui ne doit pas exister, dossier vide retiré si le clone échoue), création d'un dépôt, ajout, renommage et changement d'URL d'un remote, annulation du dernier commit (refusée s'il est déjà sur une branche distante, changements gardés indexés), cherry-pick, revert, tag léger ou annoté, merge (ou squash), rebase, poursuite ou abandon de l'opération en cours (message préparé par Git gardé, aucun éditeur ouvert), résolution d'un conflit en gardant un côté, comparaison de deux branches (avance, retard, 100 commits, fichiers), ajout d'un motif au `.gitignore`. Pas encore d'écran : elles arrivent avec MIG-111 |
| GitHub Rust (migration) | `crates/nexora-github` (`client`, `slots`, `auth`, `repos`, `alias`, `wire`), `crates/nexora-app` (`github`, `views/github`) | Client REST avec `ureq`, en TLS et avec les certificats de Windows (SChannel, aucun magasin de certificats embarqué) : réponses GET gardées en base avec leur ETag (requête conditionnelle, un `304` ne coûte rien du quota), durées de validité par ressource (dépôt 1 h, branche 2 min, liste 5 min, utilisateur 6 h), quatre requêtes à la fois données par priorité (action, vue, page, fond), lectures identiques en cours partagées, trois tentatives des lectures, écritures une à la fois sans nouvelle tentative, quota lu dans les en-têtes (le fond attend sous 10 %), pause secondaire (`Retry-After`), mode hors ligne après trois échecs réseau (copie en cache servie comme périmée, travail de fond suspendu), liens de pagination suivis seulement vers l'API ; erreurs en codes `GITHUB_*` (dont `GITHUB_ORG_RESTRICTED` avec l'organisation), jeton refusé : compte marqué expiré. Connexion par jeton personnel (vérifié par `GET /user`) ou Device Flow (scopes de base `repo`, `read:org`, `user:email`, autres seulement parmi une liste fixe), jeton dans le coffre système (référence `github:<id>`), déconnexion qui efface jeton, compte, cache et dépôts connus. Service de l'application : dépôts locaux liés à GitHub (remote `origin`, sinon celui de la branche suivie, sinon le premier ; alias SSH résolus par `ssh -G`), niveau (remote, accessible, indisponible ou archivé), état de synchronisation jamais « synchronisé » sans vérification sur GitHub de moins d'une heure (`REMOTE_CHANGED_SINCE_FETCH` quand GitHub a des commits non récupérés), vérification de tous les dépôts dans la tâche `github.sync` (quatre à la fois, jamais de `git fetch`) après la connexion et selon `github.syncInterval`, profil relu toutes les 6 h, sonde chaque minute hors ligne, cache purgé après 30 jours, dépôt reclassé quand ses remotes changent ; co-auteurs (adresse privée GitHub) et attribution des commits au compte. Événements `github.accountChanged`, `github.connectionChanged`, `github.rateLimited`, `github.repositoriesChanged`. Écrans : Paramètres › GitHub (route `/settings/github` : compte, méthode, badge connecté, expiré ou hors ligne, date de vérification, permissions accordées et ajout de permissions par le navigateur, lien vers les jetons de GitHub, quota avec barre et renouvellement, actualisation de tous les dépôts, intervalle `github.syncInterval`, déconnexion confirmée qui ouvre ensuite la page de révocation de GitHub) ; dialogue de connexion (par le navigateur : code à copier, page de GitHub ouverte, compte à rebours, attente annulée à la fermeture ; ou par jeton, saisi dans un champ masqué) ; entrée de la barre de statut (compte, hors ligne, connexion expirée ou quota sous 10 % en avertissement, relue toutes les 30 secondes, ouvre Paramètres › GitHub) |
| Découverte Rust (migration) | `crates/nexora-discovery` | Scan en lecture seule, comme la version Go. Plan : tout l'ordinateur (volumes présents et inclus, profil de l'utilisateur parcouru d'abord comme racine à part), dossiers choisis (sans ceux contenus dans un autre, dans un dossier système ou dans une exclusion de l'utilisateur) ou cibles ; `DISCOVERY_NO_ROOTS` quand rien ne reste ; empreinte du plan sur 16 chiffres hexadécimaux (FNV-1a). Exclusions : dossiers système, dossiers à la racine des volumes Windows, caches et dépendances par nom, sorties de compilation seulement dans un projet, suffixes de chemin, dossiers de l'application, règles de l'utilisateur (chemin, nom ou glob, éventuellement limitées à un dossier), fichier `.nexora-ignore` ; règles intégrées désactivables, test d'un dossier avec la règle qui l'exclut. Parcours : en profondeur d'abord, plusieurs threads par volume (2 à 4 sur SSD, 1 sur disque dur, 2 sinon), volumes en parallèle, priorité basse, profondeur 64 au plus, liens suivis sur demande avec détection des boucles, lecture limitée à 10 s sur un lecteur réseau, lecteur perdu reconnu ; pause et annulation vérifiées tous les 32 dossiers. Détection sans lancer Git : dépôts, worktrees, sous-modules (lus dans `.gitmodules`, chemins sortant du dépôt ignorés), dépôts nus sur demande, projets sans Git par leurs marqueurs ; `HEAD` et remotes lus dans les fichiers (URL sans identifiants), fichiers dématérialisés jamais lus. Fusion dans le catalogue par lots de 200 ou toutes les 500 ms (technologies, monorepo, parent, dépôt et remotes), chemins retirés par l'utilisateur jamais réimportés, projets disparus marqués quand leur dossier n'existe plus, projets des volumes absents marqués indisponibles. Volumes enregistrés (nouveaux disques fixes inclus), dossiers choisis, historique des scans, scans interrompus fermés au démarrage. Ajout d'un dossier à la main (racine de disque refusée, chemin masqué de nouveau affiché), dossiers masqués et leur restauration, déplacement d'un projet vers son nouveau dossier (`CONFLICT` si un autre projet l'occupe). Vérification sans scan : dossier disparu marqué disparu (ou volume indisponible quand le disque est absent), dossier revenu de nouveau actif, identité Git et technologies relues. Suppression du dossier d'un projet vers la Corbeille, refusée (`PROJECT_DELETE_REFUSED`) pour une racine de disque, le profil de l'utilisateur et ses parents, les dossiers de NEXORA, un lien ou une jonction, et un dossier découvert qui n'est pas un dépôt. Langage principal estimé en arrière-plan, recalculé après 7 jours. Surveillance des fichiers clés de 100 dépôts au plus (favoris puis récemment ouverts : `HEAD`, index, configuration, branches, marqueurs de projet), changements regroupés par dépôt pendant 300 ms (`discovery.repositoryChanged`). Remotes signalés par git enregistrés quand ils ont changé (URL sans identifiants, `origin` ou le premier comme remote principal, événement `git.remotesChanged`). Événements `discovery.*`. Dans l'application (`crates/nexora-app`, `discovery`) : scans lancés en tâche de fond `discovery.scan` avec les réglages de l'utilisateur (seuls les dépôts GitHub gardés), un au démarrage (scans interrompus de la session précédente fermés d'abord), puis planifié (24 h par défaut, ordinateur inactif depuis 5 minutes et sur secteur si demandé), scan d'un dossier à la demande ; pause, reprise et annulation ; scan mis en pause sur batterie et repris sur secteur, ralenti quand l'ordinateur est occupé (utilisateur actif et processeurs chargés à 70 %) ; vérification des projets toutes les 15 minutes, langages toutes les 5 minutes, liste des dépôts surveillés rafraîchie chaque minute ; un marqueur modifié fait détecter le projet de nouveau. `NEXORA_DISCOVERY_ROOTS` remplace le plan dans les builds de développement. Pas encore d'interface |
| Paramètres et tâches Rust (migration) | `crates/nexora-settings`, `crates/nexora-jobs` | Registre des 45 paramètres de la version Go (mêmes clés, types, bornes et défauts), validation, écriture atomique, événement `settings.changed`, stockage dans la table `settings` (`DbStore`). Tâches de fond : priorités, doublons refusés, pause, reprise, annulation, panique isolée, arrêt borné, progression limitée à un événement par 100 ms ; planificateur de tâches périodiques |
| Logs Rust (migration) | `crates/nexora-app` (`logging`) | Lignes JSON dans un fichier par jour gardé 14 jours, secrets masqués sur chaque ligne, niveau réglable à chaud ou imposé par `NEXORA_LOG_LEVEL`, bibliothèques limitées aux avertissements hors niveau `debug`, console colorée en développement |
| Secrets | `secrets` | `secrets.Store` sur le coffre du système (Gestionnaire d'identifiants Windows), service `NEXORA`, références `github:<id>`, `env:<profil>:<variable>`, 2 560 octets au plus. Jamais de repli en clair. Type `secrets.Secret` affiché `***` partout (texte, JSON, logs) sauf `Reveal()` |
| Masquage | `secrets` | `RedactingHandler` remplace dans les logs les tokens GitHub (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`), les en-têtes `Authorization`, les jetons `Bearer`, les clés privées et les identifiants dans les URL |
| Tâches de fond | `jobs` | `Manager.Submit` : 4 tâches à la fois, priorités, une seule tâche par couple type et cible (`JOB_ALREADY_RUNNING`), progression publiée au plus toutes les 100 ms, pause et reprise aux points de contrôle (`Checkpoint`), annulation, panique convertie en échec `INTERNAL` avec la pile dans le log. `Scheduler` : tâches périodiques (intervalle lu à chaque vérification, délai initial, condition, jamais deux exécutions simultanées, panique rattrapée) |
| Paramètres | `settings` | Chaque module déclare ses paramètres (clé, type, défaut, contraintes, catégorie). Écriture validée et atomique, événement `settings.changed` ; seules les valeurs différentes du défaut sont stockées ; une valeur devenue invalide reprend le défaut |
| Services liés | `app` | Chaque méthode passe par `invoke` : log du nom, de la durée et du code de résultat (jamais des arguments), panique convertie en `INTERNAL`. `MarshalError` n'envoie que le code, les paramètres et `retryable` |

### Socle frontend

- **Requêtes** : clés par domaine dans `shared/lib/query-keys.ts` (`queryKeys.app.info()`, `queryKeys.settings.all`, `queryKeys.jobs.all`, `queryKeys.discovery.*`, `queryKeys.projects.*`, `queryKeys.git.*`, `queryKeys.terminal.*`).
- **Événements** : `bindBackendEvents` (monté par `App`) : `settings.changed` invalide les paramètres, `jobs.progress` et `jobs.finished` mettent à jour la liste des tâches, `discovery.progress` met à jour l'état du scan, les autres événements de découverte et `git.statusChanged` invalident les projets, un changement de `git.path` invalide l'état de Git, un changement du shell personnalisé invalide la liste des shells, `app.resync` invalide toutes les requêtes.
- **Sélecteur de dossier** : `ipc.dialogs.chooseFolder` ouvre le dialogue natif du système (dossiers uniquement).
- **Presse-papiers et liens** : `ipc.clipboard.readText` et `writeText` (presse-papiers du système) ; `ipc.browser.openURL` ouvre un lien `http` ou `https` dans le navigateur et refuse les autres schémas.
- **Streams** : `ipc.terminal.connect` ouvre le stream binaire `terminal` (voir section 7).
- **Préférences** : lues au démarrage (`loadPreferences`, avant le premier rendu), enregistrées 300 ms après la dernière modification (`bindPreferences`), réappliquées quand elles changent ailleurs.
- **Erreurs** : `useAppErrorHandler` (notification d'erreur traduite, sauf annulation), `ErrorState` pour les erreurs affichées dans une vue, composant d'erreur de route (`RouteError`) : une vue qui plante n'emporte pas la fenêtre et propose de réessayer. Les erreurs non gérées et les erreurs de rendu sont écrites dans le log de l'application (`AppService.LogFrontend`).
- **Tâches de fond** : indicateur dans la barre de statut, visible quand une tâche existe ; sa fenêtre liste les tâches avec leur progression et permet de les mettre en pause, de les reprendre ou de les annuler.

Détails : [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md).

### Design system

- **Tokens** (`shared/styles/tokens.css`) : couleurs sémantiques (`bg`, `bg-subtle`, `bg-elevated`, `surface`, `border`, `text`, `text-muted`, `text-faint`, `accent`, `success`, `warning`, `danger`, `info`), couleurs Git (`git-added`, `git-modified`, `git-deleted`, `git-renamed`, `git-untracked`, `git-conflict`, `git-ignored`), états de synchronisation, 16 couleurs ANSI par thème, rayons (4/6/8 px), ombres, couches (z-index), durées d'animation (100/150/250 ms). Tailwind les expose en utilitaires (`bg-surface`, `text-muted`…) ; aucun composant n'utilise de couleur brute.
- **Thèmes** : sombre (par défaut), clair, ou celui du système (suivi en direct). Couleur d'accent : 6 préréglages ou une couleur libre ; le texte posé dessus (noir ou blanc) est choisi pour rester lisible. Contraste WCAG AA vérifié par un test sur les textes principaux des deux thèmes. `public/theme-init.js` applique le thème avant le premier rendu (pas de flash). L'option « Réduire les animations » et `prefers-reduced-motion` ramènent les durées à 0.
- **Typographie** : Inter (interface) et JetBrains Mono (code), embarquées ; échelle dense 11/12/13/14/16/20 px.
- **Composants** (`shared/ui`, importés par `@/shared/ui`) : `Icon`, `TechIcon` (logo d'un langage ou d'une technologie, jeu SVG local sous CC0, icône générique sinon ; voir [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md)), `Button`, `IconButton`, `Input`, `Textarea`, `SearchInput`, `NumberInput`, `Field`, `Select`, `Combobox`, `MultiSelect`, `Checkbox`, `RadioGroup`, `Switch`, `Slider`, `SegmentedControl`, `Dialog`, `ConfirmDialog`, `DropdownMenu`, `ContextMenu`, `Tooltip`, `Tabs`, `TabBar` (onglets fermables et réordonnables), `Badge`, `Tag`, `Kbd`, `KbdSequence`, `Avatar`, `StatusDot`, `Spinner`, `Skeleton`, `ProgressBar`, `Toaster` et `toast`, `EmptyState`, `ErrorState`, `ViewHeader`, `OfflineBanner`, `RelativeTime`, `DataList` (liste virtualisée : tri, sélection multiple, clavier, colonnes redimensionnables, regroupement), `TreeView` (arbre virtualisé, chargement paresseux). Ils reposent sur Radix UI et sont utilisables entièrement au clavier. `CodeBlock` : code en lecture seule coloré par Shiki (cœur, thèmes GitHub clair et sombre et grammaires chargés à la première utilisation ; moteur d'expressions régulières JavaScript, sans WebAssembly ; jetons rendus en texte, jamais en HTML), numéros de ligne, bouton de copie ; 30 langages et leurs alias (extensions de fichiers).
- **`ConfirmDialog`** : obligatoire pour les opérations destructrices. Il liste les conséquences, donne le focus initial à « Annuler » et peut exiger la saisie d'un texte (nom de branche…).
- **Galerie** : `/__dev/ui` (commande « Open component gallery »), dans les deux thèmes, en build de développement uniquement ; elle est retirée des builds de production.

### Shell de l'application

- **Disposition** : barre du haut (espace de travail provisoire, fil d'Ariane, déclencheur de la palette, boutons des panneaux, état GitHub, notifications), barre latérale, zone centrale, panneau inférieur (terminal) et panneau de détails à droite, barre de statut (projet actif et branche, terminaux, état de la découverte avec lien vers sa vue, tâches de fond, zone réservée aux extensions). Les panneaux sont redimensionnables et repliables ; la barre latérale se replie en icônes. Les valeurs affichées dans la barre de statut viennent de `shared/state/status.ts`, alimenté par les modules à venir.
- **Barre latérale** : Dashboard, Projects, GitHub, Terminals, Tasks, Notes, Snippets, Environments, Search, Extensions, Settings. L'ordre et les entrées masquées se règlent dans « Personnaliser la barre latérale » (glisser-déposer ou clavier) ou par clic droit. Settings ne peut pas être masqué. Sous les entrées, la section *Favorites* liste les projets favoris (15 au plus, logo de leur langage ; nom en info-bulle quand la barre est repliée) ; l'étoile de la liste des projets les épingle ou les retire.
- **Routage** (TanStack Router, historique par `#`) : `/dashboard`, `/projects` (projets GitHub et dossiers ajoutés ; double-clic ou Entrée ouvre un projet), `/projects/$projectId` (titre et chemin du projet) et ses sections (`git`, `github`, `terminals`, `tasks`, `notes`), `/github`, `/terminals`, `/tasks`, `/notes`, `/snippets`, `/environments`, `/search`, `/extensions`, `/settings/general`, `/settings/appearance`, `/settings/terminal`. La dernière route est rouverte au lancement. Fondu de 150 ms entre les vues.
- **Raccourcis** (`shared/shortcuts`) : registre central avec portées (`global`, `view`, `dialog`, `terminal`), combinaisons à accords (`Ctrl+K Ctrl+S`), détection des conflits, touches physiques (indépendantes de la disposition AZERTY ou QWERTY). Dans un terminal, seules la palette, l'aide, le panneau inférieur et les raccourcis des terminaux (portée `terminal`) restent actifs. Les raccourcis s'affichent dans les menus et les info-bulles.

| Raccourci | Action |
|---|---|
| `Ctrl+K` | Palette de commandes |
| `Ctrl+/` | Liste des raccourcis |
| `Ctrl+B` · `Ctrl+J` · `Ctrl+Alt+B` | Barre latérale · panneau inférieur · panneau de détails |
| `Ctrl+1` à `Ctrl+6` | Dashboard, Projects, GitHub, Terminals, Tasks, Notes |
| `Ctrl+,` | Settings |
| `Ctrl+Shift+T` | Nouveau terminal (shell par défaut) |
| `Ctrl+Tab` · `Ctrl+Shift+Tab` | Terminal suivant · précédent (dans un terminal) |
| `Ctrl+F` | Recherche dans la sortie (dans un terminal) |
| `Alt+flèches` | Volet voisin (dans un terminal) |
| `Ctrl+Shift+Entrée` · `Ctrl+Shift+W` | Agrandir ou restaurer le volet · fermer le terminal (dans un terminal) |

- **Palette de commandes** (`features/search`) : commandes de navigation, de disposition, d'apparence et de découverte (ouvrir la vue, lancer un scan), regroupées ; recherche sans tenir compte des accents. Les sources de recherche (projets, fichiers, notes) arrivent en Phase 14.

## 4. Installation et commandes

Installation complète et dépannage : [docs/DEVELOPMENT.md](./docs/DEVELOPMENT.md).

| Outil | Version |
|---|---|
| Go | 1.26 minimum (toolchain 1.27.5) |
| Node.js / pnpm | 24 ou plus / 10 |
| `wails3` · `goose` | v3.1.0 · v3.30.2 (`go install`, via `task tools`) |
| `sqlc` · `golangci-lint` | 1.31.1 · 2.16.0 (binaires vérifiés par SHA-256, via `task tools`) |
| Task | v3 |
| Rust (migration) | 1.100.0 (`rust-toolchain.toml`), cible `x86_64-pc-windows-msvc`, Build Tools de Visual Studio (C++) |
| `cargo-deny` (migration) | 0.22.3 (`cargo install --locked cargo-deny` ; requis en CI, facultatif en local) |

| Commande | Effet |
|---|---|
| `task tools` | Installe les outils aux versions épinglées |
| `task doctor` | Vérifie Go, Node, pnpm, Git, Wails et WebView2 |
| `task dev` | Application avec rechargement à chaud ; lit `.env` |
| `task dev:web` | Interface seule dans un navigateur, backend simulé |
| `task build` | `bin/nexora.exe`, version et commit injectés |
| `task run` · `task package` | Lance le binaire · crée l'installateur NSIS |
| `task generate` | Bindings TypeScript, code sqlc, surface IPC |
| `task migrate:new -- <nom>` | Crée une migration SQL numérotée |
| `task fmt` | Formate le Go (gofumpt, goimports) et le frontend (Prettier) |
| `task lint` | golangci-lint, couches, ESLint, Prettier, TypeScript, traductions |
| `task i18n:check` | Traductions complètes, arguments ICU cohérents, aucune traduction vide, aucune clé inconnue ou inutilisée |
| `task i18n:extract` | Ajoute à toutes les langues, avec une valeur vide à traduire, les clés utilisées dans le code et absentes des fichiers |
| `pnpm --dir frontend screenshots:pseudo` | Captures des écrans principaux en pseudo-langue `en-XA`, thèmes clair et sombre, dans `frontend/pseudo-screenshots/` (mode `dev:web` lancé ; `PLAYWRIGHT_CHANNEL=chrome` pour Chrome installé) ; échoue si un texte n'est pas traduit |
| `task test` · `task test:integration` | Tests Go et frontend · tests Go avec le tag `integration` |
| `task licenses` | Vérifie les licences des dépendances Go |
| `cargo xtask doctor` | Vérifie Rust (version figée), Git 2.40 ou plus, les Build Tools C++ ; signale `cargo-deny` et NSIS |
| `cargo xtask lint` | `rustfmt --check`, `clippy` (avertissements bloquants), règles de couches, traductions (`i18n-check`), licences à jour, `cargo deny check` |
| `cargo xtask test` | Tests de l'espace de travail Rust |
| `cargo xtask check-layers` | Dépendances autorisées entre crates, `unsafe` réservé à `nexora-platform`, lints communs hérités par chaque crate |
| `cargo xtask i18n-convert` | Réécrit les catalogues Fluent à partir des catalogues ICU JSON de la version Go (`frontend/src/locales`) |
| `cargo xtask i18n-check` | Mêmes messages en anglais et en français, aucune traduction vide, mêmes variables, chaque clé écrite dans le code Rust (`msg!`, `msg_prefix!`) définie ; `--unused` liste les clés que le code Rust n'utilise pas encore |
| `cargo xtask i18n-extract` | Ajoute à toutes les langues, avec une valeur vide, les clés utilisées par le code Rust et absentes des catalogues |
| `cargo xtask licenses` | Régénère la partie Rust de `THIRD_PARTY_NOTICES.md` (`--check` : échoue si elle n'est pas à jour) |
| `cargo xtask build` · `run` · `dev` | Build release de `nexora.exe` (avec l'identifiant GitHub de `NEXORA_GITHUB_CLIENT_ID` s'il est défini) · le lance · version de développement |
| `cargo xtask gallery` | Ouvre la galerie des composants natifs (version de développement) |

Les dépendances npm publiées depuis moins de 7 jours sont refusées (`frontend/.npmrc`).

## 5. Configuration

### Dossiers de l'application

| Contenu | Emplacement (Windows) |
|---|---|
| Base `nexora.db`, état de la fenêtre `window.json`, disposition de la version Rust `layout.json` | `%APPDATA%\NEXORA\data\` |
| Sauvegardes de la base (quotidiennes, manuelles, avant chaque migration, avant une restauration) | `%APPDATA%\NEXORA\backups\` |
| Logs `nexora.log` | `%LOCALAPPDATA%\NEXORA\logs\` |
| Cache (prévu) | `%LOCALAPPDATA%\NEXORA\cache\` |

Les dossiers sont créés au démarrage avec des droits réservés à l'utilisateur.

### Variables d'environnement

| Variable | Lue par | Effet |
|---|---|---|
| `NEXORA_DATA_DIR` | Toutes les versions | Place `data`, `backups`, `logs` et `cache` dans ce dossier |
| `NEXORA_LOG_LEVEL` | Toutes les versions | Niveau de log (`debug`, `info`, `warn`, `error`) ; prioritaire sur le paramètre `advanced.logLevel` |
| `NEXORA_GITHUB_CLIENT_ID` | Build (`task build`, `cargo xtask build`) | Identifiant de l'OAuth App GitHub, lu à la compilation (`option_env!`) dans la version Rust ; absent, le Device Flow est indisponible et seule la connexion par jeton reste |
| `NEXORA_DISCOVERY_ROOTS` | Build de développement | Liste de dossiers (séparateur du système) : le scan parcourt seulement ces dossiers |

En développement (`task dev`, tag `dev`), le fichier `.env` est chargé sans écraser les variables déjà définies (modèle : `.env.example`). Les builds de release ignorent `.env`. Les autres variables de `.env.example` sont réservées aux phases suivantes.

### Paramètres

Stockés dans la table `settings` de la base (valeurs différentes du défaut uniquement) et modifiés par `SettingsService` :

| Clé | Type | Valeurs | Défaut |
|---|---|---|---|
| `general.language` | Liste | `system`, `en`, `fr`, `en-XA` (pseudo-localisation) | `system` : langue du système si elle est disponible, sinon anglais |
| `appearance.theme` | Liste | `system`, `dark`, `light` | `system` |
| `appearance.accent` | Texte | Couleur `#rrggbb` | `#5b5bd6` |
| `appearance.reduceMotion` | Booléen | | `false` |
| `advanced.logLevel` | Liste | `debug`, `info`, `warn`, `error` | `info` (`debug` en développement) ; appliqué sans redémarrage |
| `discovery.mode` | Liste | `full_computer`, `selected_roots` | `full_computer` |
| `discovery.nestedRepositories` | Booléen | Chercher des dépôts dans les dépôts | `false` |
| `discovery.followSymlinks` | Booléen | Suivre les liens et jonctions | `false` |
| `discovery.includeBare` | Booléen | Lister les dépôts nus | `false` |
| `discovery.concurrency` | Entier | 0 à 16 (0 : selon le type de disque) | `0` |
| `discovery.maxDepth` | Entier | 1 à 64 | `64` |
| `discovery.submodulesAsProjects` | Booléen | Lister les sous-modules comme des projets à part | `false` |
| `discovery.verifyInterval` | Entier | Minutes entre deux vérifications des projets connus, 0 à 1 440 (0 : jamais) | `15` |
| `discovery.watchLimit` | Entier | Dépôts surveillés en direct, 0 à 1 000 (0 : aucun) | `100` |
| `discovery.rescanInterval` | Entier | Heures entre deux scans complets planifiés, 0 à 168 (0 : jamais) | `24` |
| `discovery.rescanWhenIdle` · `discovery.rescanOnPower` | Booléen | Scan planifié seulement après 5 minutes sans saisie · seulement sur secteur | `true` · `true` |
| `discovery.pauseOnBattery` | Booléen | Mettre en pause un scan sur batterie | `true` |
| `discovery.throttleWhenBusy` | Booléen | Ralentir un scan quand l'ordinateur est occupé | `true` |
| `github.syncInterval` | `off` · `15` · `60` · `360` | Rafraîchissement périodique des dépôts sur GitHub (jamais de `git fetch`) | `60` |
| `git.path` | Texte | Chemin de l'exécutable `git` (1 024 caractères au plus) ; vide : `git` du `PATH` | vide ; appliqué sans redémarrage |
| `git.pullStrategy` | `ff-only` · `rebase` · `merge` | Stratégie du pull | `ff-only` |
| `git.autoFetch` · `git.autoFetchInterval` | Booléen · Entier | Fetch périodique des dépôts favoris et ouverts · intervalle en minutes (5 à 1 440) | non · 15 |
| `git.protectedBranches` | Texte | Branches dont un commit demande une confirmation, séparées par des virgules | `main, master` |
| `editor.default` | Texte | Identifiant de l'éditeur par défaut (`vscode`, `cursor`, `jetbrains:goland`…) ; vide : le premier trouvé | vide |
| `editor.customCommand` | Texte | Ligne de commande personnalisée (1 024 caractères au plus) | vide |
| `backup.daily` · `backup.keep` | Booléen · Entier | Sauvegarde quotidienne de la base · nombre de sauvegardes quotidiennes gardées (1 à 60) | `true` · `7` |
| `terminal.customShellPath` · `terminal.customShellArgs` | Texte | Shell proposé en plus des shells détectés : chemin absolu d'un `.exe` ou `.com`, arguments (1 024 caractères au plus) | vide |
| `terminal.fontFamily` | Texte | Police du terminal (sans `;`, `{`, `}`, `<`, `>`, `\`) ; vide : police de l'interface | vide |
| `terminal.fontSize` · `terminal.lineHeight` | Entier | 8 à 32 · 100 à 200 (% de la taille) | `13` · `120` |
| `terminal.cursorStyle` · `terminal.cursorBlink` | Liste · Booléen | `block`, `bar`, `underline` | `block` · `true` |
| `terminal.copyOnSelect` | Booléen | Copier la sélection automatiquement | `false` |
| `terminal.rightClick` | Liste | `copyPaste`, `paste`, `none` | `copyPaste` |
| `terminal.warnMultilinePaste` | Booléen | Confirmer un collage de plusieurs lignes | `true` |
| `terminal.defaultShell` | Texte | Identifiant du shell par défaut ; vide : PowerShell 7, sinon Windows PowerShell, sinon l'invite de commandes | vide |
| `terminal.maxSessions` | Entier | Terminaux ouverts en même temps, 1 à 100 | `50` |
| `terminal.scrollbackMB` | Entier | Tampon de sortie par terminal, 1 à 16 Mo | `2` |
| `terminal.restore` · `terminal.restoreContent` | Booléen | Rouvrir les terminaux au démarrage · réafficher leur ancienne sortie | `true` · `true` |
| `terminal.runStartupOnRestore` | Booléen | Lancer les commandes de démarrage approuvées à la réouverture | `false` |

### Préférences locales de l'interface

Enregistrées par la WebView dans son stockage local (conservé entre les lancements) :

| Clé | Contenu |
|---|---|
| `nexora.appearance` · `nexora.language` | Copie des paramètres d'apparence et de langue, lue par `theme-init.js` avant le premier rendu ; la base reste la référence |
| `nexora.sidebar` | Ordre et entrées masquées de la barre latérale |
| `nexora.layout.main` · `nexora.layout.workspace` | Tailles et état replié des panneaux |
| `nexora.lastRoute` | Dernière vue ouverte |

### Logs

- Fichier `nexora.log` (une ligne JSON par entrée) dans le dossier des logs ; en développement, copie lisible et colorée sur la sortie d'erreur (heure, niveau `DBG`/`INF`/`WRN`/`ERR` en couleur, message en gras, attributs ; couleurs désactivées si `NO_COLOR` est défini).
- Rotation chaque jour et à 20 Mo, fichiers conservés 14 jours.
- Champs communs : `time`, `level`, `msg`, `module` (`app`, `process`, `jobs`, `settings`, `events`, `frontend`, `wails`…). Les messages de Wails sont limités aux avertissements, sauf au niveau `debug`.
- Tous les messages passent par le masquage des secrets (section 3).

### Fichiers de build

| Fichier | Contenu |
|---|---|
| `build/config.yml` | Nom (`NEXORA`), identifiant (`com.nexora.app`), mode dev |
| `build/windows/info.json` | Informations de version du `.exe` |
| `build/windows/wails.exe.manifest` | DPI `PerMonitorV2`, `longPathAware`, `asInvoker` |
| `internal/core/version.go` | `Version`, `Commit`, `GitHubClientID`, remplacés au build par `-ldflags -X` |

## 6. Base de données

- **Fichier** : `nexora.db` (voir section 5). Pilote `modernc.org/sqlite` (Go pur) ([ADR-0004](./docs/adr/0004-sqlite-goose-sqlc.md)). Sur chaque connexion : WAL, clés étrangères actives, `busy_timeout` 5 s, `synchronous=NORMAL`, `temp_store=MEMORY`.
- **Connexions** : une seule connexion d'écriture (`db.Tx` : transaction qui prend le verrou d'écriture dès son début, annulée en cas d'erreur ou de panique) et plusieurs connexions en lecture seule (`db.Read`). `db.Err` convertit les erreurs SQLite en codes (`NOT_FOUND`, `DB_BUSY`, `DB_CORRUPTED`, `DB_UNAVAILABLE`, `CONFLICT`).
- **Migrations** : `internal/db/migrations`, embarquées et appliquées au démarrage par goose, chacune dans une transaction. Avant de modifier une base existante, une copie est écrite dans le dossier des sauvegardes (`nexora-v<version>-<date>.db`, par `VACUUM INTO`). Une base créée par une version plus récente de l'application n'est jamais modifiée : le démarrage s'arrête avec `DB_NEWER_THAN_APP`. Une migration publiée n'est plus jamais modifiée.
- **Sauvegardes** (`db.Backups`) : copies cohérentes (`VACUUM INTO`) dans le dossier des sauvegardes, nommées `nexora-<type>-<AAAAMMJJ-hhmmss>.db` (`daily`, `manual`, `beforeRestore`) ou `nexora-v<version>-….db` (avant une migration). Sauvegarde quotidienne si la dernière a plus de 24 h (vérifié toutes les heures, paramètres `backup.daily` et `backup.keep` : 7 gardées). **Restauration** : `BackupService.Restore` écrit `restore.json` à côté de la base et relance l'application (`--after-pid` : la nouvelle instance attend la fin de l'ancienne) ; au démarrage, avant d'ouvrir la base, `ApplyPendingRestore` range la base actuelle (et ses fichiers WAL) dans les sauvegardes (`beforeRestore`) et copie la sauvegarde choisie. **Intégrité** : `PRAGMA integrity_check` deux minutes après le démarrage (aussitôt après une restauration) puis chaque jour ; un échec publie `app.databaseDamaged`.
- **Conventions du schéma** : tables `STRICT`, identifiants UUIDv7 en `TEXT`, dates en millisecondes UTC (`INTEGER`), booléens `0`/`1`, aucun secret en base.
- **Requêtes** : `internal/db/queries`, compilées par sqlc dans `internal/db/sqlc`.

| Migration | Contenu |
|---|---|
| `00001_init.sql` | Table `app_meta` (`key`, `value`, `updated_at`) |
| `00002_core_schema.sql` | `settings` (clé, valeur JSON, date) ; `projects` (nom, chemin et clé de chemin unique, source, statut, favori, Git, projet parent, éditeur, couleur, icône, dates) ; `project_technologies` ; `tags` (nom unique sans casse) ; `project_tags` ; `recent_activity` |
| `00003_discovery.sql` | `discovery_volumes` (numéro de série unique, inclusion, dernier scan complet) ; `discovery_roots` (dossiers choisis) ; `discovery_exclusions` (type, motif, volume) ; `discovery_runs` (mode, statut, compteurs, code d'erreur) ; `discovery_checkpoints` (réservée aux points de reprise) ; `ignored_paths` ; `git_repositories` (type, dossier Git, branche, commit, inclusions de configuration, dernière activité) ; `git_remotes` (nom, URL sans identifiants, hébergeur, propriétaire, nom, clé du dépôt). Colonnes `volume_id` et `last_seen_run_id` ajoutées à `projects` |
| `00004_git_status.sql` | Statut Git ajouté à `git_repositories` : dépôt sans commit, upstream, avance, retard, nombres de fichiers indexés, modifiés, non suivis et en conflit, date de lecture, code d'erreur de la dernière lecture |
| `00005_exclusion_scope.sql` | `discovery_exclusions` reconstruite : tous les types de règles (`path`, `name`, `glob`, `suffix`, `buildOutput`, pour désactiver une règle par défaut), dossier de portée (`scope_path`, `scope_key`) à la place du volume |
| `00006_detected_language.sql` | `projects.detected_language` (langage de l'échantillon de fichiers), `language_checked_at` (index) |
| `00010_github.sql` | `github_accounts` (compte, jamais le jeton), `github_api_cache` (réponses et ETag), `github_repositories` (métadonnées, accès, vérification), `github_ssh_aliases` |
| `00009_git_last_commit.sql` | `git_repositories.last_commit_at`, `last_commit_subject`, `last_commit_author` |
| `00008_project_notes.sql` | `projects.short_notes` (notes courtes) |
| `00007_project_modules.sql` | `projects.workspace_kind` ; `project_modules` (modules d'un monorepo, chemins relatifs) |
| `00011_terminal.sql` | `terminal_profiles` (projet ou global, nom, type, shell, arguments, mode et valeur du dossier, variables JSON, commande de démarrage et empreinte approuvée, icône, couleur, position) ; `saved_commands` (projet ou global, commande, sous-dossier, profil, favori, bouton, empreinte approuvée, exécutions) ; `command_history` (commande, projet, date, code de sortie ou `NULL`) ; `terminal_sessions` (terminaux à restaurer : titre, shell, profil, projet, dossier, contenu sérialisé optionnel) ; `terminal_layout` (disposition JSON, ligne unique) |

| Requête | Effet |
|---|---|
| `GetMeta` | Lit une valeur de `app_meta` |
| `SetMeta` | Crée ou met à jour une valeur |
| `ListSettings` · `UpsertSetting` · `DeleteSetting` | Lecture et écriture des paramètres |
| `discovery.sql` | Volumes, racines, exclusions (de l'utilisateur, règles par défaut désactivées), scans, chemins ignorés (liste, rétablissement) ; vérification des projets (`ListProjectsToVerify`, `GetProjectToVerify`), sous-modules (`SetProjectParent`), modules de monorepo, langages à calculer (`ListLanguageCandidates`, `SetDetectedLanguage`) ; création, mise à jour et statut des projets découverts, technologies, dépôts et remotes ; `ListDiscoveredProjects` (projet, dépôt, remote principal, nombre de clones, technologies) |
| `projects.sql` | `ListProjects` (filtres, tri, pagination et total en une requête, métadonnées, sous-modules, monorepo), tags (`ListTags`, `InsertTag`, `UpdateTag`, `DeleteTag`, `AddProjectTag`, `RemoveProjectTag`, `MoveTagProjects`), activité (`InsertActivity`, `ListProjectActivity`, `PurgeActivity`), `SetProjectOpened`, `SetProjectModified`, `GetProject`, `InsertProject`, `UpdateProjectMetadata`, `SetProjectFavorite`, `SetProjectUserStatus`, `RemoveProject` |
| `github.sql` | Compte (`GetGitHubAccount`, `UpsertGitHubAccount`…), cache (`GetGitHubCache`, `PutGitHubCache`, `TouchGitHubCache`, `PurgeGitHubCache`), `ListGitHubRemotes` (remotes GitHub et alias), `CountLocalOnlyRepositories`, métadonnées et vérification des dépôts, alias SSH |
| `terminal.sql` | Profils (`ListTerminalProfiles`, `GetTerminalProfile`, `UpsertTerminalProfile`, `SetTerminalProfilePosition`, `SetTerminalProfileStartupHash`, `DeleteTerminalProfile`), commandes (`ListSavedCommands`, `GetSavedCommand`, `UpsertSavedCommand`, `SetSavedCommandApproval`, `MarkSavedCommandRun`, `DeleteSavedCommand`), historique (`InsertCommandHistory`, `SetCommandHistoryExit`, `ListCommandHistory`, `PurgeCommandHistory` : 1 000 gardées), disposition (`ListTerminalSessions`, `ClearTerminalSessions`, `InsertTerminalSession`, `GetTerminalLayout`, `SetTerminalLayout`) |
| `git.sql` | `ListStatusRepositories` · `GetStatusRepository` (dépôts à lire), `UpdateGitStatus`, `SetGitStatusError`, `GetLastCommit` · `SetLastCommit`, `GetGitRepositoryID` · `ListGitRemotes` (synchronisation des remotes), `ListWatchTargets` (dépôts favoris et ouverts récemment à surveiller) |

## 7. API interne (services liés et événements)

### Services liés

| Service | Méthode | Retour | Description |
|---|---|---|---|
| `AppService` | `Info()` | `dto.AppInfo` | Version, commit, système, architecture, version de Go, dossiers |
| `AppService` | `LogFrontend(level, message)` | — | Écrit une erreur du frontend dans le log (`error`, `warn` ou `info` ; message tronqué à 4 Ko et masqué) |
| `SettingsService` | `GetAll()` | objet clé → valeur | Valeur actuelle de chaque paramètre |
| `SettingsService` | `Set(values)` | — | Valide et enregistre jusqu'à 64 paramètres, tous ou aucun ; `INVALID_ARGUMENT` avec la clé fautive dans `params.field` |
| `SettingsService` | `Reset(keys)` | — | Rétablit le défaut des clés données (toutes si la liste est vide) |
| `SettingsService` | `Schema()` | `dto.SettingDefinition[]` | Description des paramètres (type, défaut, valeurs, bornes, catégorie) |
| `JobsService` | `List()` | `dto.Job[]` | Tâches en attente, en cours ou en pause |
| `JobsService` | `Cancel(id)` · `Pause(id)` · `Resume(id)` | — | Contrôle d'une tâche ; `NOT_FOUND` si elle est terminée, `CONFLICT` si son état ne le permet pas |
| `DiscoveryService` | `Volumes()` | `dto.DiscoveryVolume[]` | Volumes connus (présents ou non), avec type, SSD, inclusion, dernier scan |
| `DiscoveryService` | `SetVolumeIncluded(id, included)` | — | Inclut ou exclut un volume des scans complets |
| `DiscoveryService` | `Roots()` · `AddRoot(path)` · `RemoveRoot(id)` | | Dossiers du mode `selected_roots` ; `AddRoot` valide le chemin (`pathguard`) et exige un dossier existant |
| `DiscoveryService` | `Start()` | identifiant de tâche | Relance la recherche des dépôts GitHub (aussi lancée automatiquement à chaque démarrage, quand la fenêtre est prête) ; lance un scan (tâche `discovery.scan`, priorité basse) avec les paramètres actuels ; `DISCOVERY_ALREADY_RUNNING` si un scan tourne |
| `DiscoveryService` | `Pause()` · `Resume()` · `Cancel()` | — | Contrôle du scan en cours |
| `DiscoveryService` | `Status()` | `dto.DiscoveryStatus` | Scan en cours, état de sa tâche, dernière progression |
| `DiscoveryService` | `Runs()` | `dto.DiscoveryRun[]` | 20 derniers scans |
| `DiscoveryService` | `AddProject(path)` | identifiant | Ajoute un dossier choisi par l'utilisateur, sur GitHub ou non |
| `DiscoveryService` | `DeleteFromDisk(id)` | — | Envoie le dossier du projet dans la Corbeille et le retire de NEXORA (voir [docs/DISCOVERY.md](./docs/DISCOVERY.md#suppression-de-lordinateur)) |
| `DiscoveryService` | `IgnoreProject(id)` | — | Masque le projet dans NEXORA et l'ajoute aux chemins ignorés (aucun fichier touché) |
| `DiscoveryService` | `ExcludePath(path)` · `TestExclusion(path)` | | Exclut un dossier ; indique la règle qui exclurait un chemin |
| `DiscoveryService` | `Exclusions()` | `discovery.Exclusion[]` | Règles par défaut et système (avec leur état), puis celles de l'utilisateur |
| `DiscoveryService` | `AddExclusion(kind, pattern, scope)` | identifiant | Règle `path`, `name` ou `glob`, limitée au dossier `scope` s'il n'est pas vide ; validée (`INVALID_ARGUMENT`, `PATH_INVALID`) |
| `DiscoveryService` | `RemoveExclusion(id)` · `SetDefaultExclusion(kind, pattern, enabled)` | — | Retire une règle de l'utilisateur ; active ou désactive une règle par défaut (`NOT_FOUND` si elle n'existe pas) |
| `DiscoveryService` | `IgnoredPaths()` · `RestoreIgnored(key)` | `discovery.IgnoredPath[]` · identifiant | Projets masqués ; en rétablit un (identifiant du projet, vide si son dossier n'existe plus) |
| `DiscoveryService` | `ScanFolder(path)` | identifiant de tâche | Scan ciblé d'un disque ou d'un dossier existant (`DISCOVERY_ALREADY_RUNNING` si un scan tourne) |
| `ProjectsService` | `List(filter)` | `dto.ProjectPage` | Dépôts GitHub et dossiers ajoutés à la main correspondant au filtre (texte, statuts, tags, langages, technologies, favoris, volume, états Git), favoris d'abord ; 1 000 au plus par page (`limit`, `offset`), avec `total` et `hasMore` |
| `ProjectsService` | `Get(id)` | `dto.Project` | Un projet, quel que soit son statut ; `NOT_FOUND` sinon |
| `ProjectsService` | `SetFavorite(id, favorite)` · `SetFavorites(ids, favorite)` | — | Épingle ou retire un ou plusieurs projets des favoris |
| `ProjectsService` | `Update(id, metadata)` | — | Nom affiché, description, notes courtes, éditeur, couleur, icône (validés) |
| `ProjectsService` | `SetStatus(ids, status)` | — | `active`, `archived` ou `hidden` (1 000 projets au plus) ; un projet disparu garde son statut |
| `ProjectsService` | `Remove(ids, forget)` | — | Retire de NEXORA sans toucher au disque ; avec `forget`, les chemins sont masqués pour les recherches suivantes |
| `ProjectsService` | `Relocate(id, path)` | — | Projet disparu : nouveau dossier (existant, pas déjà un projet : `CONFLICT`), relu aussitôt |
| `ProjectsService` | `Open(id, target)` | — | `editor` ou `explorer` ; dossier existant exigé (`PATH_NOT_FOUND`), `EDITOR_NOT_FOUND` sans éditeur ; dernière ouverture, activité, `projects.opened` |
| `ProjectsService` | `Editors()` · `Activity(id)` | `dto.Editor[]` · `dto.Activity[]` | Éditeurs installés (le défaut marqué) ; 30 derniers événements du projet |
| `ProjectsService` | `Tags()` · `CreateTag(name, color, ids)` · `UpdateTag(id, name, color)` · `DeleteTag(id)` · `MergeTags(source, target)` · `SetTag(ids, tagId, add)` | `dto.Tag[]` · `dto.Tag` | Tags avec leur nombre de projets ; création (ou tag existant de même nom) donnée aux projets ; renommage (`TAG_NAME_TAKEN`) ; suppression ; fusion ; ajout ou retrait sur des projets |
| `GitService` | `Info()` | `dto.GitInfo` | `git` utilisable ou non, version trouvée, version minimale, code d'erreur ; n'échoue jamais |
| `GitService` | `Status(projectId)` | `dto.GitStatus` | Lit le statut Git du projet (5 000 fichiers au plus, `truncated` sinon), l'enregistre et publie `git.statusChanged` ; `GIT_NOT_A_REPO` pour un dossier sans dépôt, un dépôt nu ou un projet disparu |
| `BackupService` | `List()` · `Create()` | `db.BackupFile[]` · `db.BackupFile` | Sauvegardes de la base (nom, type, date, taille), la plus récente d'abord ; sauvegarde manuelle |
| `BackupService` | `Restore(name)` · `Reveal()` | — | Relance l'application sur la sauvegarde `name` (un nom de fichier du dossier des sauvegardes, jamais un chemin : `INVALID_ARGUMENT`, `NOT_FOUND`) ; montre le dossier des sauvegardes |
| `TerminalService` | `Shells()` | `dto.TerminalShell[]` | Shells détectés (type, chemin, version de PowerShell 7, distribution WSL, défaut, code d'erreur du shell personnalisé) ; détection relancée à chaque appel |
| `TerminalService` | `Open(req)` | `dto.TerminalSession` | Ouvre un terminal : shell (vide : shell par défaut), projet, profil (son shell, ses arguments, son dossier et ses variables ; sa commande de démarrage seulement si elle est approuvée), titre, taille. Les arguments et le dossier ne viennent que d'un profil enregistré ; un sous-dossier passe par `pathguard`. `TERMINAL_LIMIT_REACHED` au-delà de la limite |
| `TerminalService` | `Rename(id, title)` · `Activity()` | — · `dto.TerminalActivity[]` | Renomme un terminal (80 caractères) ; terminaux qui exécutent un programme et son nom |
| `TerminalService` | `Profiles(projectId)` · `SaveProfile(p)` · `DuplicateProfile(id, name)` · `DeleteProfile(id)` · `ReorderProfiles(ids)` · `ApproveStartup(id)` · `SuggestedProfiles(projectId)` | `dto.TerminalProfile[]` · `dto.TerminalProfile` · — | Profils globaux et du projet ; enregistrement validé (sous-dossier relatif seulement dans un projet, noms de variables, pas de saut de ligne) : modifier la commande de démarrage retire son approbation ; profils suggérés d'après les manifests, jamais enregistrés d'eux-mêmes |
| `TerminalService` | `Commands(projectId)` · `SaveCommand(c)` · `DeleteCommand(id)` · `SuggestedCommands(projectId)` | `dto.TerminalCommand[]` · `dto.TerminalCommand` · `dto.TerminalSuggestion[]` | Commandes enregistrées ; modifier le texte retire l'approbation ; commandes détectées (`package.json` avec npm, pnpm, yarn ou bun, `go.mod`, `Cargo.toml`, Compose, `Taskfile.yml`, `Makefile`, à la racine et dans `web`, `frontend`, `client`, `app`, `ui`, `backend`, `server`, `api`) |
| `TerminalService` | `RunCommand(req)` | `dto.TerminalSession` | Lance une commande enregistrée ou suggérée, dans un nouveau terminal nommé d'après elle ou dans le terminal actif. `TERMINAL_CONSENT_REQUIRED` sans approbation enregistrée (même texte) ni `approve` ; une suggestion exige toujours `approve` et n'est jamais retenue ; `remember` enregistre l'approbation. Dans un nouveau terminal PowerShell ou Git Bash, la commande est le programme du shell et son code de sortie est enregistré ; ailleurs, elle est saisie dans le shell |
| `TerminalService` | `History(projectId, limit)` | `dto.TerminalHistoryEntry[]` | Dernières commandes lancées par l'application (code de sortie quand il est connu) |
| `TerminalService` | `SaveLayout(layout, sessions)` · `Layout()` · `Restore(saved, cols, rows)` | — · `dto.TerminalLayout` · `dto.TerminalSession` | Disposition (JSON, 64 Ko au plus) et terminaux à rouvrir (50 au plus, contenu de 512 Ko au plus, ignoré si `terminal.restoreContent` est désactivé) ; réouverture avec le même shell, profil et dossier (dossier du projet s'il a disparu), sans commande de démarrage sauf `terminal.runStartupOnRestore` |
| `TerminalService` | `ConfirmClose()` | — | Ferme l'application après la confirmation demandée par `terminal.closeRequested` |
| `TerminalService` | `Start(shellId, projectId, cols, rows)` | `dto.TerminalSession` | Ouvre un terminal avec un shell détecté, dans le dossier du projet `projectId` (identifiant du catalogue, `NOT_FOUND` s'il est inconnu) ou dans le dossier personnel si `projectId` est vide ; aucun chemin ni argument ne vient du frontend. `NOT_FOUND` pour un shell inconnu, `TERMINAL_LIMIT_REACHED` au-delà de 50 terminaux, taille de 1 à 1 000 |
| `TerminalService` | `Sessions()` | `dto.TerminalSession[]` | Terminaux ouverts, du plus ancien au plus récent |
| `TerminalService` | `Resize(id, cols, rows)` · `Close(id)` | — | Redimensionne un terminal ; le ferme avec tous ses processus |
| `TerminalService` | `OpenPath(id, path, line, column)` | — | Chemin cliqué dans la sortie du terminal `id` (relatif : au dossier de départ du terminal) : fichier ouvert dans Visual Studio Code à la ligne s'il est installé, sinon montré dans l'Explorateur. Chemin existant exigé (`PATH_NOT_FOUND`), rien n'est exécuté |
| `GitService` | `RequestStatuses(projectIds)` | — | Lit d'abord le statut des projets visibles (500 au plus) |
| `GitService` | `Details(projectId)` | `dto.GitDetails` | Statut, opération en cours, date du dernier fetch, dernier commit, identité, remotes (synchronisés), branche protégée, taille du dépôt |
| `GitService` | `Diff(projectId, req)` · `Images(projectId, path, staged)` | `dto.GitDiff` · `dto.GitImages` | Diff d'un fichier (`unstaged`, `staged`, `untracked` ; espaces ignorés ; plus de 1 Mo à la demande) ; versions avant et après d'une image (data URL, SVG exclu) |
| `GitService` | `Stage` · `StageAll` · `Unstage` · `Discard(projectId, tracked, untracked, permanent)` | — | Index ; annulation (fichiers non suivis à la corbeille) |
| `GitService` | `Commit(projectId, message, amend)` · `CommitWarnings(projectId)` · `SetIdentity(projectId, name, email, global)` | hash · `dto.GitWarning[]` · — | Commit (hooks, `git.commitCreated`, activité) ; fichiers indexés à vérifier (secret, volumineux) ; identité Git |
| `GitService` | `Fetch(projectId, remote)` · `Pull(projectId, autostash)` · `Push(projectId, req)` | — | Dans une tâche annulable avec progression ; stratégie du pull réglable ; publication, push forcé `--force-with-lease`, tags |
| `GitService` | `FetchMany(projectIds)` | identifiant de tâche | Fetch de plusieurs dépôts (tâche `git.fetchMany`) |
| `GitService` | `Branches` · `Switch(projectId, branch, remote, stash)` · `CreateBranch` · `DeleteBranch(projectId, name, force)` · `DeleteRemoteBranch` · `RenameBranch` | `dto.GitBranch[]` · — | Branches locales et distantes ; `GIT_BRANCH_NOT_MERGED` (`branch`, `commits`) sans `force` |
| `GitService` | `Log(projectId, req)` · `CommitDetail(projectId, hash)` | `dto.GitCommit[]` · `dto.GitCommitDetail` | Historique paginé (recherche, toutes les branches, un fichier) ; fichiers et diff d'un commit |
| `GitService` | `Stashes` · `StashPush` · `StashDiff` · `StashApply(projectId, index, pop)` · `StashDrop` | `dto.GitStash[]` · — | Stash |
| `GitService` | `UndoCommit` · `CherryPick` · `Revert` · `CreateTag` · `Merge(projectId, branch, squash)` · `Rebase` · `ContinueOperation(projectId, abort)` · `ResolveConflict(projectId, path, side)` · `Ignore` · `CompareBranches` · `LeftChanges` | — · `dto.GitBranchComparison` · index | Parité GitHub Desktop (voir docs/GITHUB_INTEGRATION.md) ; `Discard` garde une copie dans `<données>/discarded` ; `Switch` avec stash crée « NEXORA: changes left on <branche> » |
| `GitHubService` | `Status()` | `dto.GitHubStatus` | Compte, Device Flow disponible, en ligne, quota, scopes |
| `GitHubService` | `LoginWithToken(token)` · `DeviceStart(extraScopes)` · `DeviceWait(id)` · `DeviceCancel(id)` · `Logout()` | `dto.GitHubAccount` · `dto.GitHubDevice` | Connexion (le jeton va au coffre, jamais dans une réponse) et déconnexion |
| `GitHubService` | `Repositories()` · `Project(projectId)` · `Refresh(projectId)` · `RefreshAll()` | `dto.GitHubRepositories` · `dto.GitHubRepo` · tâche | Dépôts liés à GitHub, niveau, accès, synchronisation |
| `GitHubService` | `UserRepositories(force)` · `Organizations()` · `Collaborators(projectId)` · `Attribution(projectId)` | listes · `dto.GitHubAttribution` | Clonage, co-auteurs, attribution des commits |
| `GitHubService` | `Clone(url, parent, name)` · `CreateRepository(req)` · `Publish(projectId, req)` · `Fork(projectId, org)` · `SyncFork` · `UpdateRemoteURL` | identifiant de projet · — | Opérations de GitHub Desktop |
| `ProjectsService` | `OpenFile(id, path)` | — | Ouvre un fichier du projet dans son éditeur |
| `GitService` | `Refresh()` | identifiant de tâche | Relit le statut de tous les dépôts (tâche `git.status`, 4 à la fois) ; renvoie la tâche en cours s'il y en a une. Lancé aussi après chaque recherche de projets |

`dto.AppInfo` : `version`, `commit`, `os`, `arch`, `goVersion`, `paths` (`data`, `logs`, `cache`).

La liste de référence est générée dans [docs/SECURITY.md](./docs/SECURITY.md#surface-ipc).

### Streams

| Stream | Contenu |
|---|---|
| `terminal` | Une connexion par terminal affiché : saisie clavier et accusés de réception vers Go, sortie et code de sortie vers le frontend, en trames binaires. Protocole : [docs/TERMINAL.md](./docs/TERMINAL.md#protocole-du-stream-terminal) |

### Événements

Les événements sont publiés sur le bus Go ; seuls ceux de la liste suivante sont transmis au frontend, avec leur type déclaré à Wails (bindings typés, émission refusée si le type ne correspond pas). Un événement ne contient jamais de secret ni de contenu de fichier.

| Événement | Charge utile | Envoi au frontend |
|---|---|---|
| `app.ready` | `version` | À l'affichage de la fenêtre |
| `settings.changed` | `keys` (clés modifiées, triées) | Immédiat |
| `jobs.progress` | `id`, `kind`, `state`, `done`, `total`, `phase`, `message` | Regroupé : au plus un envoi toutes les 250 ms par tâche, le dernier état est toujours envoyé |
| `jobs.finished` | `id`, `kind`, `state` (`succeeded`, `failed`, `cancelled`), `code` | Immédiat |
| `discovery.started` | `runId`, `mode`, racines | Immédiat |
| `discovery.progress` | `runId`, durée, compteurs, progression par racine (état, dossier en cours, dossiers par seconde) | Regroupé : au plus un envoi toutes les 250 ms par scan |
| `discovery.rootCompleted` | `runId`, racine, compteurs, annulée ou non | Immédiat |
| `discovery.projectsDiscovered` | `runId`, nouveaux projets (identifiant, nom, chemin, GitHub ou non) | Immédiat, par lot |
| `discovery.projectsMissing` | `ids` | Immédiat |
| `discovery.projectsVerified` | Projets vérifiés, disparus, disque absent, revenus, durée | Immédiat |
| `discovery.languagesDetected` | Nombre de projets examinés | Immédiat |
| `discovery.repositoryChanged` | Projet, changement Git ou de marqueur | Jamais (interne : relit le statut du dépôt surveillé) |
| `discovery.completed` | `runId`, compteurs, nouveaux, disparus, durée, annulé ou non | Immédiat |
| `discovery.failed` | `runId`, `code` | Immédiat |
| `git.statusChanged` | `projectIds` | Immédiat, par lot de 25 projets (file : groupés sur 300 ms) |
| `git.remotesChanged` | `projectId` | Immédiat |
| `git.commitCreated` | `projectId`, `hash`, `subject` | Immédiat |
| `github.accountChanged` | `connected`, `status` | Immédiat |
| `github.connectionChanged` | `online` | Immédiat |
| `github.rateLimited` | `limit`, `remaining`, `reset`, `pausedUntil` | Immédiat |
| `github.repositoriesChanged` | `projectIds` | Immédiat |
| `git.operationCompleted` | `projectId`, `operation`, `ok`, `code` | Immédiat |
| `projects.opened` | `projectId` | Immédiat : la liste se met à jour |
| `terminal.closeRequested` | `busy` (terminaux qui exécutent un programme) | Immédiat : la fermeture de la fenêtre est suspendue jusqu'à la confirmation (`TerminalService.ConfirmClose`) |
| `app.databaseDamaged` | `code` | Immédiat : message d'erreur persistant invitant à restaurer une sauvegarde |
| `app.resync` | — | Quand le pont a perdu des événements : le frontend recharge ses données |
| `core.busLagged` | — | Jamais (interne : signale à un abonné Go qu'il a perdu des événements) |

### Erreurs

Une méthode liée en échec renvoie `{"code": "...", "params": {...}, "retryable": true|false}`. Le message de la cause reste dans le log. Côté frontend, l'erreur devient un `AppError` (un code inconnu devient `UNKNOWN`) et son message est la clé `common:errors.<CODE>`, traduite en anglais et en français (vérifié par un test Go pour chaque code).

| Domaine | Codes |
|---|---|
| Général | `INTERNAL`, `INVALID_ARGUMENT`, `NOT_FOUND`, `CONFLICT`, `CANCELLED`, `TIMEOUT` (relançable), `PERMISSION_DENIED`, `UNSUPPORTED_PLATFORM` |
| Chemins | `PATH_INVALID`, `PATH_OUTSIDE_ROOT`, `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED`, `PATH_TOO_LONG` (paramètre `path`) |
| Base de données | `DB_UNAVAILABLE`, `DB_MIGRATION_FAILED`, `DB_NEWER_THAN_APP` (`version`, `supported`), `DB_CORRUPTED`, `DB_BUSY` (relançable), `DB_BACKUP_FAILED` |
| Processus | `PROCESS_NOT_FOUND`, `PROCESS_FAILED` (`exitCode`), `PROCESS_TIMEOUT` (relançable), `PROCESS_OUTPUT_TOO_LARGE` (paramètre `program`) |
| Secrets | `SECRET_STORE_UNAVAILABLE`, `SECRET_NOT_FOUND`, `SECRET_TOO_LARGE` (paramètre `ref`) |
| Tâches de fond | `JOB_ALREADY_RUNNING` (`kind`) |
| Terminal | `TERMINAL_LIMIT_REACHED` (`limit`), `TERMINAL_CONSENT_REQUIRED` (commande non approuvée) |
| Git | `GIT_NOT_INSTALLED` (`minimum`), `GIT_VERSION_UNSUPPORTED` (`version`, `minimum`), `GIT_NOT_A_REPO`, `GIT_DUBIOUS_OWNERSHIP`, `GIT_LOCKED`, `GIT_CONFLICT`, `GIT_AUTH_REQUIRED`, `GIT_NON_FAST_FORWARD`, `GIT_NETWORK` (relançable), `GIT_REF_INVALID` (`ref`), `GIT_FAILED` (`output` : sortie de Git et des hooks, identifiants masqués), `GIT_DIRTY`, `GIT_NOTHING_TO_COMMIT`, `GIT_IDENTITY_MISSING`, `GIT_NO_UPSTREAM`, `GIT_DIVERGED`, `GIT_BRANCH_NOT_MERGED` (`branch`, `commits`), `GIT_BRANCH_EXISTS` (`branch`), `GIT_COMMIT_PUSHED` |
| GitHub | `GITHUB_NOT_CONNECTED`, `GITHUB_OFFLINE` (relançable), `GITHUB_AUTH_EXPIRED`, `GITHUB_FORBIDDEN` (`scopes`), `GITHUB_ORG_RESTRICTED` (`org`), `GITHUB_NOT_FOUND`, `GITHUB_VALIDATION` (`message` de GitHub), `GITHUB_RATE_LIMITED` (`reset`), `GITHUB_UNAVAILABLE` (relançable), `GITHUB_TOKEN_INVALID`, `GITHUB_DEVICE_FLOW_UNAVAILABLE`, `GITHUB_DEVICE_EXPIRED`, `GITHUB_DEVICE_DENIED` |
| Projets | `TAG_NAME_TAKEN` (`name`), `EDITOR_NOT_FOUND` |
| Découverte | `DISCOVERY_ALREADY_RUNNING`, `DISCOVERY_NO_ROOTS` (rien à parcourir), `PROJECT_DELETE_REFUSED` (`reason` : `volumeRoot`, `protectedFolder`, `notRepository`, `link`), `TRASH_FAILED` |

## 8. Sécurité

Résumé ; détail dans [docs/SECURITY.md](./docs/SECURITY.md).

- Huit services liés (application, paramètres, tâches de fond, découverte, projets, Git, terminal, sauvegardes) ; `BackupService` ne manipule que des fichiers du dossier des sauvegardes, désignés par leur nom ; `ProjectsService.Open` ne lance qu'un éditeur détecté (ou la commande `.exe` des paramètres) ou l'Explorateur, sur le dossier d'un projet connu, et `Remove` ne touche jamais le disque ; aucun ne renvoie le contenu d'un fichier. `GitService` lance `git status` en lecture seule, sur le dossier d'un projet connu, désigné par son identifiant. `TerminalService` ne lance que les shells détectés (ou le shell personnalisé des paramètres), dans le dossier personnel, celui d'un projet du catalogue ou celui d'un profil enregistré ; les arguments ne viennent que d'un profil enregistré ; une commande enregistrée ou suggérée ne s'exécute qu'après consentement (empreinte SHA-256 du texte approuvé, toute modification redemande l'accord ; une suggestion n'est jamais retenue), et une commande de démarrage seulement si elle est approuvée ; la restauration ne relance aucune commande sauf option ; un chemin cliqué dans la sortie est ouvert dans Visual Studio Code ou montré dans l'Explorateur, jamais exécuté ; la saisie passe par le stream `terminal`, joignable seulement depuis la fenêtre de l'application (aucun port réseau). Tous les processus d'un terminal meurent avec lui ou avec NEXORA. Une seule méthode supprime des fichiers (`DeleteFromDisk`) : elle n'accepte qu'un identifiant de projet connu, envoie le dossier à la Corbeille et refuse les disques, le dossier utilisateur, les dossiers de NEXORA et les liens ; le frontend exige de taper le nom du projet. Chaque méthode valide ses entrées ; la liste des méthodes liées est vérifiée en CI.
- La découverte ne fait que lire : elle n'écrit dans aucun dossier parcouru, ne lit jamais un fichier à la demande (OneDrive), ne suit pas les liens par défaut et ne demande jamais d'élévation. Les URL de remotes sont enregistrées sans identifiants.
- Programmes externes : uniquement par `process.Runner` (pas de shell, arguments séparés, programme résolu en chemin absolu, arbre de processus confiné et tué à l'annulation) ; programme détaché (`Launch`) : `.exe` uniquement, jamais un fichier `.bat` ou `.cmd`. Git ne peut jamais attendre des identifiants (`GIT_TERMINAL_PROMPT=0`, `askpass` désactivé).
- Port de débogage de WebView2 : builds de développement seulement (`NEXORA_REMOTE_DEBUGGING_PORT`).
- Chemins venant de l'extérieur : `pathguard` (syntaxe, liens résolus, confinement dans une racine).
- Secrets : coffre du système uniquement, jamais en base, dans les logs, les événements ou les DTO ; masquage des motifs connus dans tous les logs.
- Le frontend ne reçoit jamais le message brut d'une erreur, seulement son code.
- Content Security Policy stricte dans les builds de production.
- Jamais d'élévation de privilèges ; dossiers de données en `0700`.
- `.env` lu uniquement en développement.
- Chaîne d'approvisionnement : délai de 7 jours pour npm, outils binaires vérifiés par SHA-256, `gosec`, `govulncheck`, `pnpm audit`, `gitleaks`, Dependabot.

## 9. Tests et qualité

| Commande | Portée |
|---|---|
| `go test ./...` | Erreurs et identifiants ; bus (abonné lent, arrêt, accès concurrents) ; `pathguard` (traversées, liens, noms de périphériques, fuzzing `FuzzPathGuard`) ; plateforme (volumes, priorité basse, identifiant de fichier, attributs depuis une liste de dossier) ; configuration Git (syntaxe, remotes, `insteadOf`, `HEAD`, fuzzing `FuzzParse`) ; Git (statut sur des sorties réelles enregistrées, fuzzing `FuzzParseStatus` et `FuzzValidateRef`, arguments et environnement, erreurs reconnues, dépôts réels sans commit, modifiés, HEAD détaché, dossier sans dépôt, `git` absent, enregistrement en base) ; catalogue des projets (filtres, pagination, favoris, retrait sans toucher au disque, langage principal) ; pseudo-terminal ConPTY (sortie, saisie, code de sortie, redimensionnement, arbre de processus tué, débit mesuré) ; programme détaché (lancement, dossier, refus des chemins relatifs et des fichiers batch) ; terminal (profils et approbations par empreinte, suggestions de commandes et de profils sur des projets simulés, tampon circulaire et rejeu, processus descendants, consentement exigé, code de sortie d'une commande lancée avec PowerShell, sous-dossier d'un profil, disposition enregistrée et restaurée, confirmation de fermeture ; détection des shells sur une installation simulée, alias du Store, liste WSL, shell personnalisé, regroupement de la sortie massive et des lignes en flot, écho immédiat, contrôle de flux, reconnexion, protocole du stream, dossier d'un projet, chemins cliqués, session réelle avec `cmd.exe`) ; Git sans attente d'identifiants malgré un `askpass` (serveur HTTP local) ; Git réel (renommage, conflit, avance et retard sur un remote local, sous-module, worktree) ; outils de test (`testdb`, `fstree` avec jonctions et dossiers interdits, `gitrepo`) ; URL de remotes (45 formes, identifiants retirés, fuzzing) ; marqueurs de projets ; découverte sur des arborescences synthétiques (exclusions, `.nexora-ignore`, worktree, sous-module, dépôt nu, dépôts imbriqués, boucle de jonction, projets disparus, annulation, plan de scan) ; processus (sortie, code de sortie, délai, sortie trop grande, UTF-16, arbre tué à l'annulation, programme du dossier courant refusé) ; secrets (affichage masqué, coffre, coffre indisponible, corpus de tokens masqués) ; base (connexions, transactions, mise à niveau depuis chaque version précédente avec sauvegarde, base plus récente intacte) ; paramètres ; tâches de fond (priorités, déduplication, pause, annulation, panique, arrêt borné) ; services liés et pont d'événements ; traduction de chaque code d'erreur ; catalogue de traductions Go ; dossiers et `.env` ; état de la fenêtre ; contrôle des couches ; rapport de surface IPC |
| `go test -bench . ./internal/db` | Insertion (~830 ns par ligne) et recherche FTS5 (~0,3 ms sur 10 000 documents) |
| `go test -bench . ./internal/projects` | Liste de 5 000 projets (~11 ms par page) |
| `go test -bench RefreshAll ./internal/git` | Statut de 100 dépôts réels (~1 s avec 4 lectures en parallèle) |
| `go test -bench ScanGeneratedTree ./internal/discovery` | Scan d'un arbre généré de 781 dossiers (~0,3 s) |
| `pnpm --dir frontend test` | Shell (navigation, version, palette, raccourcis, dernière route, routes de projet, barre latérale) ; composants (clavier, focus, accessibilité axe-core) ; registre des raccourcis (portées, accords, conflits) ; persistance de la barre latérale ; événements du backend et cache de requêtes ; projets (liste et état Git, filtres côté backend, page suivante, favoris et barre latérale, ouverture au clavier, Git absent, suppression après saisie du nom, ajout d'un dossier et lecture de son statut, rafraîchissement, recherche en cours, barre de statut) ; logos des technologies ; terminal (protocole, démarrage du shell par défaut, collage avec confirmation, clic droit, code de sortie et redémarrage dans le même volet, session perdue, rattachement après rechargement avec rejeu, aucun shell, onglets, splits et agrandissement, renommage, confirmation de fermeture d'un terminal et de l'application, disposition enregistrée et restaurée, restauration désactivée, consentement d'une commande détectée et d'une commande enregistrée, profils et approbation de la commande de démarrage, profil suggéré, onglet d'un projet filtré, paramètres, détection des chemins cliquables, ouverture dans un projet, mesure de latence activée seulement sur demande) ; synchronisation des préférences ; tâches de fond dans la barre de statut ; erreur de route et remontée des erreurs ; contraste AA des tokens ; formats `Intl` ; parité des traductions et pseudo-localisation ; erreurs et relances |
| `task lint` | golangci-lint (gosec, depguard, revive…), `checklayers`, ESLint (`i18next/no-literal-string`, import des bindings, imports entre features), Prettier, TypeScript, `task i18n:check` |

## 10. Intégration continue

| Workflow | Déclencheur | Contenu |
|---|---|---|
| `ci.yml` | Push sur `main`, Pull Request | Lint Go (Windows), lint frontend (dont `i18n:check`), tests Go avec `-race` (Windows bloquant, Linux indicatif), tests frontend, fichiers générés à jour, build Windows (artefact `nexora.exe`), analyse de secrets `gitleaks`, job Rust (`cargo xtask lint`, `cargo xtask test`, build release) |
| `audit.yml` | Chaque lundi, manuel | `govulncheck`, `go-licenses`, `pnpm audit --prod`, `cargo deny check` (failles RustSec, licences) |
| `dependabot.yml` | Hebdomadaire | Mises à jour Go, npm et Cargo (délai de 7 jours) et actions GitHub |

## 11. Conventions

- Commits : [Conventional Commits 1.0.0](https://www.conventionalcommits.org/fr/v1.0.0/), en français, à l'impératif, avec `Refs: <ID>` quand une tâche de la roadmap est concernée.
- Branches : `feat/…`, `fix/…`, `docs/…`, `refactor/…`, `chore/…`, `security/…`.
- Toute modification de comportement met à jour ce fichier dans le même commit.
- Langue de l'application : anglais (source) et français. Aucun texte d'interface en dur (bloqué par ESLint) ; chaque clé existe dans les deux langues et est utilisée (`task i18n:check`). Règles : [docs/I18N.md](./docs/I18N.md).
- Le backend ne renvoie jamais de texte destiné à l'utilisateur, seulement des codes.
- Code, identifiants, commentaires et logs : en anglais.
- Les vues sont construites avec `@/shared/ui` et les tokens de design, sans couleur brute ni CSS propre.
- Les composants appellent le backend par `shared/lib/ipc.ts` uniquement ; une feature n'est importée que par son `index`.
- Une décision d'architecture = un ADR dans `docs/adr/`.
- Fins de ligne LF (`.gitattributes`, `.editorconfig`).

## 12. Licence

Le projet est distribué sous la **PolyForm Strict License 1.0.0** (texte officiel non modifié dans [LICENSE](./LICENSE), source : <https://polyformproject.org/licenses/strict/1.0.0>) :

- utilisation autorisée à des fins non commerciales ;
- consultation du code source autorisée ;
- modification, travaux dérivés et distribution interdits ;
- usage commercial soumis à une licence écrite du titulaire.

[CONTRIBUTING.md](./CONTRIBUTING.md) accorde une autorisation supplémentaire : forker et modifier le logiciel **uniquement** pour proposer une Pull Request au dépôt officiel. Le contributeur accorde au titulaire une licence sur sa contribution.

Les dépendances sont sous licences permissives (MIT, BSD, ISC, Apache-2.0, MPL-2.0, Unlicense…), listées dans [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md). Aucune n'est sous GPL ou AGPL. Les polices Inter et JetBrains Mono sont sous SIL Open Font License 1.1, qui autorise leur intégration dans l'application.

Ce n'est pas une licence open source au sens de l'OSI.

## 13. Historique de la documentation

| Date | Version | Changement |
|---|---|---|
| 2026-12-15 | 0.0.0 | Création du fichier ; ajout de la licence et du `.gitignore` |
| 2026-12-15 | 0.0.0 | Licence remplacée par PolyForm Strict 1.0.0 ; ajout de `CONTRIBUTING.md` ; anglais défini comme langue de l'application, avec traduction française |
| 2026-12-15 | 0.0.0 | Socle de l'application : Wails v3, module Go et paquets, frontend React traduit, `AppService`, CSP, commandes Task, ADR-0001 et ADR-0002 |
| 2026-12-15 | 0.0.0 | Application renommée NEXORA ; fin de la Phase 00 : SQLite, goose et sqlc, dossiers de l'application, état de la fenêtre, instance unique, lint et règles de couches, Tailwind, ESLint, client IPC, mode `dev:web`, CI, documentation technique, ADR-0003 à 0005, licences tierces |
| 2026-12-15 | 0.0.0 | Phase 01 : design system (tokens, thèmes, accent, polices, composants), shell de l'application, routage, raccourcis, palette de commandes, paramètres de langue et d'apparence, `task i18n:check`, pseudo-localisation, catalogue de traductions Go, `docs/I18N.md` |
| 2026-12-15 | 0.0.0 | Phase 02 : cœur de l'application (erreurs, bus et pont d'événements, `pathguard`, plateforme, processus, secrets et masquage, tâches de fond, paramètres, logs), schéma de base, sauvegarde avant migration, services `SettingsService` et `JobsService`, préférences enregistrées en base, socle frontend (clés de requêtes, événements, erreurs de route) |
| 2026-12-15 | 0.0.0 | Phase 03 : découverte des projets (plan de scan, exclusions, parcours parallèle, détection des dépôts et projets, rapprochement, projets disparus), lecture de la configuration Git et des URL de remotes, migration `00003_discovery.sql`, `DiscoveryService` et événements `discovery.*`, assistant de premier lancement, vue Découverte, `docs/DISCOVERY.md`, ADR-0006 |
| 2026-12-15 | 0.0.0 | Découverte limitée aux dépôts GitHub et lancée à chaque démarrage, bouton de rafraîchissement, ajout manuel d'un dossier, suppression d'un projet de l'ordinateur (Corbeille) ; assistant de premier lancement et vue Découverte retirés ; codes `PROJECT_DELETE_REFUSED` et `TRASH_FAILED` |
| 2026-12-16 | 0.0.0 | Domaine `projects` et `ProjectsService` ; détection et exécuteur Git, statut porcelaine v2, `GitService`, migration `00004_git_status.sql`, événement `git.statusChanged`, codes `GIT_*`, paramètre `git.path` ; vue *Projects* réécrite (état Git, logos, pages) et favoris dans la barre latérale ; `TechIcon` ; console colorée en développement ; `DiscoveryService.Projects` retiré |
| 2026-12-16 | 0.0.0 | Phase 07, prototype : terminal du panneau inférieur (pseudo-terminal ConPTY dans `internal/process`, paquet `terminal`, `TerminalService`, stream `terminal`, détection des shells, paramètres `terminal.*`, page *Settings › Terminal*), code `TERMINAL_LIMIT_REACHED`, `docs/TERMINAL.md`, ADR-0010 |
| 2026-12-16 | 0.0.0 | Fin du prototype : outils de test (`internal/testutil` : `testdb`, `fstree`, `gitrepo` ; fabriques du frontend), `docs/TESTING.md` ; terminal ouvert dans un projet, chemins de la sortie cliquables (`TerminalService.OpenPath`, `process.Runner.Launch`, `platform.Reveal`) ; regroupement de la sortie continue du terminal ; `askpass` désactivé pour Git ; port de débogage des builds de développement ; mesures et risques dans `docs/PERFORMANCE.md` |
| 2026-12-16 | 0.0.0 | MVP, Phase 03 : exclusions personnalisées (glob, portée, règles par défaut désactivables), projets masqués rétablissables, vérification des projets connus, surveillance `fsnotify`, scan planifié et régulé (alimentation, inactivité, charge), scan ciblé, lecteurs réseau et disques perdus, sous-modules, monorepos, langage par échantillon ; planificateur `jobs.Scheduler` ; page *Settings › Projects* ; migrations 00005 à 00007 |
| 2026-12-16 | 0.0.0 | MVP, phases 01 et 02 : `CodeBlock` (Shiki à la demande), captures de contrôle en pseudo-langue (`screenshots:pseudo`, tâche de CI), extraction des clés (`i18n:extract`) et refus des traductions vides ; sauvegardes quotidiennes et manuelles, restauration au redémarrage, vérification d'intégrité, `BackupService` ; état de l'alimentation et de l'inactivité, planificateur |
| 2026-12-16 | 0.0.0 | MVP, Phase 04 : liste des projets (recherche floue, filtres, tris, regroupements, cartes, vues sauvegardées, actions groupées, menu contextuel, raccourcis, `Ctrl+P`), métadonnées, tags, statuts, retrait, relocalisation, ouverture dans l'éditeur (`internal/editors`) ou l'Explorateur, activité et dernière modification, vue projet ; paramètres `editor.*` ; migration 00008 ; `docs/PROJECTS.md` |
| 2026-12-16 | 0.0.0 | MVP, Phase 05 : file de statuts à priorités, écritures sérialisées, vue Git d'un projet (modifications, diff, commit, historique, branches, stashes), fetch, pull, push, fetch automatique, tableau de tous les dépôts ; paramètres `git.*` ; migration 00009 ; codes Git ; `docs/GIT.md`, ADR-0007 |
| 2026-12-16 | 0.0.0 | MVP, Phase 06 : connexion GitHub (Device Flow, jeton), client REST (cache ETag, limites, priorités, hors ligne), classement des dépôts, synchronisation vérifiée, section GitHub (tableau, dépôt courant façon GitHub Desktop), clone, création, publication, fork ; opérations Git de parité Desktop ; paramètre `github.syncInterval` ; migration 00010 ; `docs/GITHUB_INTEGRATION.md`, ADR-0008 et ADR-0009 |
| 2026-12-16 | 0.0.0 | MVP, Phase 07 : gestionnaire de terminaux (onglets, splits, vue *Terminals*, onglet *Terminals* d'un projet, recherche dans la sortie), tampon de défilement rejoué (trame `r`), programme actif (`process.Descendants`), profils, commandes enregistrées et suggérées avec consentement, historique, restauration au démarrage, confirmation de fermeture ; migration `00011_terminal.sql`, requêtes `terminal.sql`, paramètres `terminal.defaultShell`, `terminal.maxSessions`, `terminal.scrollbackMB`, `terminal.restore*`, `terminal.runStartupOnRestore` ; méthodes `TerminalService` ; événement `terminal.closeRequested` ; code `TERMINAL_CONSENT_REQUIRED` |
| 2026-12-16 | 0.0.0 | Décision de migrer vers Rust et un rendu natif Skia, sans WebView (ADR-0011) ; aucun changement de l'application |
| 2026-12-16 | 0.0.0 | Migration, phase R00 : espace de travail Cargo, `cargo xtask` (build, tests, lint, couches, licences, diagnostic), `deny.toml`, job Rust de la CI et de l'audit ; aucune fonctionnalité portée |
| 2026-12-16 | 0.0.0 | Interface de la version Rust : GPUI à la place de Skia (ADR-0012), composants écrits dans le projet ; licence zlib acceptée (dépendances de GPUI) |
| 2026-12-16 | 0.0.0 | Migration, phase R01 : prototype jetable GPUI (`prototypes/r01`) et ses mesures dans `docs/PERFORMANCE.md` ; un premier prototype Skia, abandonné, sert de comparaison |
| 2026-12-16 | 0.0.0 | Phase R01 conclue (GO pour GPUI) : saisie validée à la main, objectif de mémoire révisé (ensemble de travail < 80 Mo, mémoire privée < 100 Mo) |
| 2026-12-16 | 0.0.0 | Migration, phase R02 : `nexora-core` en Rust (erreurs à codes stables, identifiants, horloge, bus d'événements) |
| 2026-12-16 | 0.0.0 | Migration, phase R02 : `pathguard` en Rust (tests de propriétés, évasion par jonction testée dans `nexora-platform`) |
| 2026-12-16 | 0.0.0 | Migration, phase R02 terminée : plateforme Windows, exécution des processus, secrets, logs, paramètres et tâches de fond en Rust |
| 2026-12-16 | 0.0.0 | Migration, phase R03 terminée : base de données compatible avec la version Go, migrations goose, requêtes, sauvegardes ; paramètres stockés en base |
| 2026-12-16 | 0.0.0 | Migration, phase R04 : fenêtre GPUI de `nexora.exe`, thème, polices, raccourcis, état de l'interface, accessibilité et tests sans fenêtre |
| 2026-12-16 | 0.0.0 | Migration, phase R04 terminée : champ de texte (IME, presse-papiers), glisser-déposer, listes à hauteurs variables, grilles, arbres, dessin sur `canvas`, fenêtres secondaires |
| 2026-12-17 | 0.0.0 | Migration, phase R06 terminée : traductions Fluent (conversion, contrôle, extraction), `Msg` et `Text`, formats par langue, pseudo-localisation, langue à chaud, erreur de démarrage traduite |
| 2026-12-17 | 0.0.0 | Migration, phase R05 terminée : composants natifs (icônes, boutons, choix, champs, liste déroulante, retours visuels, dialogues, menus, notifications, onglets, panneaux, défilement, arbre, liste de données, temps relatif, bloc de code, Markdown, logos des technologies, zone de texte multiligne) et galerie de développement (`cargo xtask gallery`) ; Tab déplace le focus ; nom et texte indicatif des champs traduits à chaque affichage |
| 2026-12-17 | 0.0.0 | Migration, phase R07 terminée : shell natif (barre du haut, barre latérale personnalisable, panneaux, barre de statut, disposition enregistrée), routeur avec historique, palette de commandes et liste des raccourcis, tableau de bord, paramètres Général et Apparence, tâches de fond, base endommagée |
| 2026-12-17 | 0.0.0 | Migration, phase R08 en cours : catalogue des projets (`nexora-projects`), lecture de la configuration Git et des URL de remote (`nexora-git`), cœur de la découverte (`nexora-discovery` : plan, exclusions, parcours, détection, fusion dans le catalogue, ajout manuel, vérification, suppression vers la Corbeille, langages, surveillance des dépôts ; scans en tâche de fond au démarrage et planifiés, régulés selon la batterie et l'activité), éditeurs détectés (`nexora-projects`), vue Projets native (recherche, filtres, tris, groupes, cartes, vues enregistrées, actions), vue projet (en-tête, onglets, Overview, Settings, dernier onglet retenu), paramètres Projets (recherche, exclusions, projets masqués, travail en arrière-plan, options) et indicateur de recherche dans la barre de statut |
| 2026-12-17 | 0.0.0 | Migration, phase R08 terminée ; phase R09 : exécuteur Git (`nexora-git` : détection et version minimale, environnement sans invite d'identifiants, codes d'erreur, écritures sérialisées), statut porcelaine v2, résumé enregistré et file de lecture par priorité ; opérations (index, commit, annulation, fetch, pull, push, branches, stashes, historique, diffs) et service Git de l'application (tâches de fond, événements, fetch automatique) ; vue Git d'un projet (modifications, diff, commit, historique, branches, stashes) et tableau de tous les dépôts : phase R09 terminée |
| 2026-12-17 | 0.0.0 | Migration, phase R10 en cours : client GitHub (`nexora-github` : cache ETag, priorités, quota, hors ligne, Device Flow et jeton dans le coffre) et service GitHub de l'application (classement des dépôts, synchronisation vérifiée, tâches de fond) ; identifiant de l'application injecté au build ; listes de la vue Git corrigées (lignes superposées) |
