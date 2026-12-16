# NEXORA

> **Le centre de contrôle de tous vos projets de développement.**
> Projets, dépôts Git, GitHub, terminaux, tâches, notes et environnements : tout est réuni dans une seule application desktop rapide, locale et sécurisée.

> [!WARNING]
> **Statut du projet : début du développement (socle technique).**
> Aucun module métier n'est disponible à ce jour : seuls le socle, le design system et le cœur de l'application existent (shell de l'application, thèmes, palette de commandes, paramètres de langue et d'apparence, infrastructure commune aux modules). Sauf mention contraire dans la section 5, tout ce qui est décrit ci-dessous est **prévu**, pas disponible. Ce qui existe réellement est décrit dans [Documentation.md](./Documentation.md).

| | |
|---|---|
| **Version** | `0.0.0` (développement du socle) |
| **Plateforme cible initiale** | Windows 10 (1809+) et Windows 11 |
| **Plateformes futures** | Linux et macOS (architecture prévue dès le départ) |
| **Stack** | Go · Wails · React · TypeScript · SQLite (migrations goose) |
| **Licence** | [PolyForm Strict 1.0.0](./LICENSE) : usage non commercial, modification par Pull Request uniquement (voir [Licence](#25-licence)) |
| **Documentation** | [Documentation.md](./Documentation.md) |
| **Roadmap** | [ROADMAP.md](./ROADMAP.md) |

---

## Sommaire

1. [Présentation](#1-présentation)
2. [Vision](#2-vision)
3. [Problème résolu](#3-problème-résolu)
4. [Objectifs](#4-objectifs)
5. [État des fonctionnalités](#5-état-des-fonctionnalités)
6. [Fonctionnalités prévues](#6-fonctionnalités-prévues)
7. [Captures d'écran](#7-captures-décran)
8. [Architecture technique](#8-architecture-technique)
9. [Stack technique](#9-stack-technique)
10. [Structure des dossiers envisagée](#10-structure-des-dossiers-envisagée)
11. [Prérequis](#11-prérequis)
12. [Installation de l'environnement de développement](#12-installation-de-lenvironnement-de-développement)
13. [Lancement en développement](#13-lancement-en-développement)
14. [Compilation](#14-compilation)
15. [Configuration](#15-configuration)
16. [Base de données](#16-base-de-données)
17. [Configuration GitHub](#17-configuration-github)
18. [Sécurité](#18-sécurité)
19. [Performance](#19-performance)
20. [Tests](#20-tests)
21. [Roadmap](#21-roadmap)
22. [Contribution](#22-contribution)
23. [Conventions de développement](#23-conventions-de-développement)
24. [Gestion des versions](#24-gestion-des-versions)
25. [Licence](#25-licence)
26. [Avertissements](#26-avertissements)
27. [Risques identifiés](#27-risques-identifiés)

---

## 1. Présentation

**NEXORA** est une application desktop destinée aux développeurs qui veulent centraliser leur environnement de travail quotidien.

Un développeur jongle aujourd'hui entre un éditeur (VS Code), un client Git (GitHub Desktop), un ou plusieurs terminaux (Windows Terminal, PowerShell, Git Bash), un explorateur de fichiers, un navigateur ouvert sur GitHub, un outil de tâches, un outil de notes et divers utilitaires. Aucun de ces outils ne communique avec les autres.

NEXORA se place **au-dessus** de ces outils et sert de **centre de contrôle** :

- il **découvre automatiquement, sur l'ensemble de l'ordinateur**, tous les projets et dépôts Git, et identifie ceux qui sont liés à GitHub ;
- il **affiche l'état** de chacun : Git, GitHub, tâches, terminaux actifs ;
- il permet d'**agir** directement : commit, push, terminal ouvert dans le bon dossier, création d'issue, etc. ;
- il **relie** les informations entre elles : une tâche liée à un projet, une note liée à un commit, un terminal lié à un workspace.

NEXORA **n'est pas un IDE**. Il ne remplace pas l'éditeur de code, il l'ouvre au bon endroit.

## 2. Vision

Devenir l'application que le développeur ouvre **en premier le matin**, et qui répond immédiatement à trois questions :

1. **Où en sont mes projets ?** Modifications non commitées, commits non poussés, branches en retard, CI en échec.
2. **Qu'est-ce que je dois faire ?** Tâches en cours ou en retard, PR en attente.
3. **Comment je reprends le travail ?** Restauration du workspace : projets, terminaux, disposition.

| Principe | Traduction concrète |
|---|---|
| **Centralisation utile** | Chaque fonctionnalité doit éviter un changement d'application. Aucune fonctionnalité « vitrine ». |
| **Rapidité** | Démarrage à froid visé sous 2 s. Aucune opération bloquante dans l'interface : tout est asynchrone. |
| **Local-first** | Toutes les données restent locales (SQLite). Aucune télémétrie. GitHub est une source optionnelle. |
| **Sécurité par défaut** | Tokens dans le coffre du système, aucune exécution automatique de commande, confirmations explicites. |
| **Modularité** | Paquets Go isolés, communication par événements. Les imports circulaires sont refusés par le compilateur Go. |
| **Identité desktop** | Densité, raccourcis clavier, panneaux redimensionnables, palette de commandes : pas un « dashboard web ». |
| **Sobriété** | Consommation CPU et mémoire maîtrisée, scan en priorité basse, appels réseau limités. |

## 3. Problème résolu

| Problème | Réponse de NEXORA |
|---|---|
| Projets éparpillés sur plusieurs disques et dossiers, parfois oubliés | Scan de **tout l'ordinateur** et inventaire unique, filtrable, avec favoris et tags |
| Dépôts GitHub clonés un peu partout sans vue d'ensemble | Détection automatique des dépôts GitHub sur tous les disques et page GitHub globale |
| Modifications non commitées ou non poussées oubliées | Vue Git et GitHub globale : état de chaque dépôt, avance/retard, modifications locales |
| Multiplication des fenêtres de terminal sans contexte | Terminaux rattachés aux projets, profils (frontend, backend, tests), splits, restauration |
| Allers-retours permanents vers github.com | PR, issues, commits distants et GitHub Actions consultables dans l'application |
| Tâches et notes déconnectées du code | Tâches et notes rattachées aux projets et aux commits, recherchables globalement |
| « Quelle version de Node, Go ou Python est installée ? » | Environment Manager : détection des outils, de leurs versions et de leurs chemins |
| Reprendre le contexte après une interruption | Workspaces : projets, terminaux et disposition sauvegardés et restaurables |

## 4. Objectifs

### Objectifs produit

- **O1** : inventorier automatiquement tous les projets présents **sur l'ensemble des disques locaux de l'ordinateur**, sans jamais modifier les fichiers découverts.
- **O2** : offrir un client Git complet pour les opérations quotidiennes, sans terminal externe.
- **O3** : offrir une vue GitHub globale fiable, qui **distingue** dépôt local, remote GitHub, dépôt GitHub accessible et dépôt inaccessible.
- **O4** : fournir un gestionnaire de terminaux multi-sessions et multi-shells, rattaché aux projets.
- **O5** : fournir tâches, notes et snippets intégrés au contexte de chaque projet.
- **O6** : permettre de sauvegarder et de restaurer des espaces de travail complets.
- **O7** : livrer une **V1.0 réellement utilisable au quotidien** sur Windows, avant d'ajouter des fonctionnalités avancées.

### Objectifs techniques

- **T1** : rester fluide avec plusieurs centaines de projets, des milliers de fichiers et plusieurs terminaux actifs.
- **T2** : ne jamais bloquer l'interface, même pendant le scan complet de l'ordinateur.
- **T3** : aucun secret en clair (base, logs, frontend).
- **T4** : une architecture portable vers Linux et macOS sans réécriture.
- **T5** : une couverture de tests significative sur les modules critiques (scan, Git, chemins, processus, GitHub, base de données).

### Non-objectifs (volontairement exclus de la V1)

- Remplacer un IDE : pas d'édition de code avancée, pas de LSP, pas de débogueur.
- Collaboration temps réel et synchronisation multi-appareils.
- Support d'autres forges que GitHub (GitLab, Bitbucket : versions futures).
- Exécution d'extensions tierces (seules l'architecture et les extensions internes sont prévues en V1).
- Modification des installations système : le gestionnaire d'environnements **observe**, il n'installe rien.

## 5. État des fonctionnalités

Ce tableau est la **source de vérité** sur l'état réel du logiciel. Il sera mis à jour à chaque livraison.

Légende : ✅ Implémentée · 🧪 Expérimentale · 🚧 En cours · 📋 Prévue · 🔭 Future (après V1.0)

### Fonctionnalités implémentées

> Le socle de l'application, la découverte et la gestion des projets, Git, GitHub et les terminaux sont en place ; les autres modules (tâches, notes, snippets, environnements, workspaces…) ne sont pas encore disponibles.

| Module | Fonctionnalité | Statut |
|---|---|---|
| Fondations | Application Wails (Go + React), base SQLite, migrations goose, CI | ✅ |
| Sauvegardes | Sauvegarde quotidienne de la base de NEXORA (7 gardées), sauvegarde manuelle, restauration en un clic, vérification de la base | ✅ |
| Cœur de l'application | Erreurs à codes stables, événements vers l'interface, logs sans secrets, exécution sécurisée de programmes, coffre de secrets du système, tâches de fond (pause, annulation), paramètres enregistrés en base, sauvegarde de la base avant mise à jour | ✅ |
| Design System | Thèmes sombre/clair, couleur d'accent, composants, shell d'application (barre latérale personnalisable, panneaux redimensionnables, barre de statut), raccourcis clavier | ✅ |
| Langues | Interface en anglais, traduction française complète, changement à chaud, aucun texte en dur (vérifié en CI) | ✅ |
| Découverte | Recherche automatique des dépôts GitHub de tout l'ordinateur à chaque lancement (lecture seule, priorité basse), bouton pour relancer la recherche, ajout manuel d'un dossier, suppression d'un projet de l'ordinateur (Corbeille, confirmation), clones multiples, projets disparus ; exclusions personnalisées, vérification et surveillance des dépôts en arrière-plan, scan planifié et régulé, sous-modules, monorepos, langage principal | ✅ |
| Projets | Liste des projets avec recherche floue, filtres, tris, regroupements, cartes et vues sauvegardées ; tags, archivage, ouverture dans l'éditeur ou l'Explorateur, vue projet ; liste des projets (langage, branche, état Git, dépôt GitHub, clones), favoris épinglés dans la barre latérale | 🚧 |
| Git | Onglet Git d'un projet : modifications, diff coloré, stage, commit (brouillon, amend, avertissements), fetch, pull, push, historique avec recherche, branches (Ctrl+Maj+B), stashes ; tableau de tous les dépôts avec fetch groupé ; statuts lus en arrière-plan par ordre de priorité | 🚧 |
| Terminal | Plusieurs terminaux en onglets et en splits (PowerShell, invite de commandes, Git Bash, WSL, shell personnalisé) dans le panneau inférieur, la vue *Terminals* et la vue projet ; profils, commandes enregistrées lancées après consentement, recherche dans la sortie, restauration au démarrage ; processus nettoyés à la fermeture | 🚧 |
| GitHub | Connexion (navigateur ou jeton), tous les dépôts GitHub de l'ordinateur avec leur synchronisation vérifiée, vue façon GitHub Desktop, cloner, créer, publier, forker | 🚧 |
| Recherche | Palette de commandes (Ctrl+K) : commandes de navigation, de disposition, d'apparence et de découverte | 🚧 |

### Fonctionnalités expérimentales

> Aucune pour le moment. Les fonctionnalités suivantes sont **prévues comme expérimentales** à leur arrivée (désactivées par défaut, derrière une option dans *Settings › Advanced*) :
> - Intégration shell : détection des commandes et des codes de sortie par commande dans le terminal.
> - Suivi du temps passé par projet (opt-in strict).
> - Rebase interactif assisté.
> - Scan accéléré NTFS (lecture de la table MFT, nécessite des droits administrateur) : après V1.0.
> - Runtime d'extensions tierces (WASM) : après V1.0.

### Fonctionnalités prévues

| Module | Fonctionnalité | Statut | Jalon | Priorité |
|---|---|---|---|---|
| Découverte | Vérification et surveillance des dépôts connus, scan planifié, exclusions modifiables dans les paramètres | ✅ | MVP | Essentielle |
| Projets | Inventaire, fiche projet, favoris, tags, filtres | ✅ | MVP | Essentielle |
| Git | Status, diff, stage, commit, push, pull, fetch, branches, stash, historique | ✅ | MVP | Essentielle |
| Git | Merge, rebase, assistant de conflits, comparaison de branches | 📋 | Beta | Importante |
| GitHub | Connexion (Device Flow), page GitHub globale, état de synchronisation | ✅ | MVP | Essentielle |
| GitHub | Commits distants, Pull Requests, Issues, Actions | 📋 | Beta | Importante |
| Terminaux | Terminaux multiples, onglets, splits, profils, terminaux par projet | ✅ | Prototype → MVP | Essentielle |
| Dashboard | Widgets (récents, favoris, Git, tâches, terminaux) | 📋 | MVP → Beta | Importante |
| Tâches | CRUD, Kanban, liste, calendrier, sous-tâches, récurrence | 📋 | Beta | Importante |
| Notes | Markdown, aperçu, dossiers, liens, historique | 📋 | Beta | Importante |
| Snippets | Bibliothèque, coloration, import/export | 📋 | Beta | Secondaire |
| Environnements | Détection d'outils, versions, variables par projet | 📋 | Beta | Secondaire |
| Fichiers | Arborescence, aperçu, état Git, favoris | 📋 | Beta | Importante |
| Recherche | Recherche multi-sources dans la palette (projets, fichiers, notes…) | 📋 | MVP → Beta | Importante |
| Workspaces | Espaces de travail, sauvegarde et restauration de disposition | 📋 | Beta | Importante |
| Notifications | Toasts, centre de notifications, préférences | 📋 | MVP → Beta | Importante |
| Extensions | Manifest, permissions, modules internes activables | 📋 | RC | Secondaire |
| Statistiques | Statistiques locales, monitoring des ressources | 📋 | RC | Secondaire |
| Paramètres | Paramètres complets, raccourcis, import/export | 📋 | MVP → RC | Essentielle |
| Mises à jour | Mise à jour signée intégrée | 📋 | RC | Essentielle |
| Extensions tierces | Runtime isolé (WASM via wazero), catalogue | 🔭 | V1.x | Future |
| Forges | GitLab, Bitbucket, GitHub Enterprise | 🔭 | V1.x / V2 | Future |
| Outils | Docker, bases de données, client API, assistant IA | 🔭 | V2+ | Future |
| Plateformes | Support officiel Linux et macOS | 🔭 | V1.x | Future |

Le détail complet (identifiants de tâches, priorités P0 à P3, complexité, critères d'acceptation) est dans [ROADMAP.md](./ROADMAP.md).

## 6. Fonctionnalités prévues

> Toutes les fonctionnalités de cette section sont **prévues** et **non implémentées**.

### 6.1 Dashboard

Tableau de bord central composé de **widgets** activables, déplaçables et redimensionnables : projets récents, favoris, derniers projets modifiés, terminaux actifs, activité Git, derniers commits, tâches en cours et en retard, notifications, statistiques, raccourcis personnalisés. La disposition est enregistrée **par workspace**.

### 6.2 Project Manager (module central)

**Découverte automatique sur tout l'ordinateur**

Par défaut, l'application analyse **l'ensemble des disques locaux** pour trouver tous les dépôts Git (et donc tous les dépôts GitHub clonés) et, si l'utilisateur le souhaite, les projets sans Git. Aucun dossier n'a besoin d'être sélectionné au préalable.

| Mode de découverte | Comportement |
|---|---|
| **Ordinateur entier** (par défaut) | Tous les disques fixes locaux (`C:\`, `D:\`, …) sont analysés. Disques amovibles, lecteurs réseau et `\\wsl$` exclus par défaut, mais activables. |
| **Dossiers choisis** | Seules les racines sélectionnées par l'utilisateur sont analysées. |
| **Ordinateur entier + exclusions personnalisées** | Scan complet en ignorant des dossiers ou disques précis. |

Au premier lancement, un écran de **consentement** explique ce qui est analysé : lecture seule, données conservées localement, rien n'est envoyé. L'utilisateur choisit le mode, avec « Ordinateur entier » présélectionné.

- **Détection** : dépôts Git (`.git` dossier ou fichier de worktree, dépôts *bare*), lecture directe de la configuration des remotes pour identifier **immédiatement** les dépôts GitHub, et fichiers marqueurs pour les technologies : `package.json`, `Cargo.toml`, `go.mod`, `pyproject.toml`, `requirements.txt`, `pom.xml`, `build.gradle`, `composer.json`, `*.sln`, `*.csproj`, `CMakeLists.txt`, `Dockerfile`, `docker-compose.yml`, etc.
- **Garde-fous du scan complet** :
  - exclusions système par défaut : `C:\Windows`, `Program Files`, `ProgramData`, `$Recycle.Bin`, `System Volume Information`, dossiers temporaires, caches de paquets ;
  - exclusions de dossiers volumineux : `node_modules`, `target`, `.venv`, `vendor`, `dist`, `build`, `.gradle` ;
  - une fois un dépôt trouvé, ses sous-dossiers ne sont pas parcourus, sauf pour les sous-modules et dépôts imbriqués si l'option est activée ;
  - liens symboliques et jonctions non suivis, avec détection des boucles ;
  - fichiers « à la demande » OneDrive jamais téléchargés ;
  - dossiers inaccessibles ignorés silencieusement et comptabilisés ;
  - aucun accès en écriture.
- **Exécution respectueuse** : scan en arrière-plan, en **priorité CPU et E/S basse**, pausable, annulable, reprenable après fermeture de l'application, avec progression détaillée par disque.
- **Mises à jour incrémentales** : les dépôts connus sont surveillés et revérifiés en continu ; un re-scan complet léger est planifié périodiquement (par défaut hebdomadaire, ou à la demande) pour trouver les nouveaux clones ; les dépôts disparus sont marqués « introuvables » et ne sont jamais supprimés automatiquement.
- **Fiche projet** : nom, chemin, description, langage principal, technologies, dates (création de la fiche, dernière ouverture, dernière modification), branche, remote, URL GitHub, état Git, favori, tags, notes.
- **Actions** : ajouter manuellement, ouvrir, ouvrir le dossier, ouvrir dans l'éditeur externe, favoris, archiver, masquer, éditer, taguer, rechercher, filtrer, trier, regrouper (par disque, dossier, langage, propriétaire GitHub…), **retirer de l'application sans toucher au disque**.
- **Vue projet** avec des onglets qui partagent le même contexte : *Overview, Files, Git, GitHub, Terminals, Tasks, Notes, Dependencies, Settings*.

### 6.3 Git Manager

- Détection : HEAD, branche, commit courant, HEAD détaché, remotes, fichiers staged / unstaged / non suivis / en conflit, opération en cours (merge, rebase, cherry-pick).
- Opérations : stage et unstage (par fichier, puis par bloc), commit (dont amend avec avertissement), fetch, pull, push, checkout, création / suppression / renommage de branche, merge, rebase, stash / pop / apply / drop, historique, diff avec coloration syntaxique, comparaison de branches, résolution assistée des conflits, annulation contrôlée.
- **Toute opération destructrice** (discard, suppression de branche non fusionnée, reset, force push, drop de stash) affiche ses conséquences et exige une confirmation explicite.
- Exécution via le **Git CLI** avec des arguments séparés (jamais de chaîne shell), sans prompt interactif et sans verrous optionnels (`--no-optional-locks`), pour ne pas gêner l'IDE de l'utilisateur.

### 6.4 GitHub Integration

- **Inventaire GitHub de tout l'ordinateur** : chaque dépôt Git trouvé par le scan complet est analysé ; ses remotes sont lus et classés.
- **Classification des dépôts** en quatre niveaux distincts :
  1. dépôt Git local (aucun remote GitHub) ;
  2. dépôt GitHub identifié par son remote (HTTPS, SSH, `ssh://`, alias SSH, réécritures `insteadOf`) ;
  3. dépôt GitHub accessible après authentification (métadonnées récupérées) ;
  4. dépôt inaccessible ou indisponible (supprimé, privé sans accès, renommé, erreur réseau).
- **Page GitHub globale** : tous les dépôts locaux liés à GitHub, avec leur emplacement sur le disque, branche locale et distante, derniers commits local et distant, avance/retard, modifications locales, visibilité, dernière synchronisation et statut de connexion. Filtres : synchronisés, en avance, en retard, divergents, modifications locales, privés, publics, sans remote, inaccessibles, **clones multiples d'un même dépôt**.
- **Synchronisation honnête** : l'application distingue l'état calculé « depuis le dernier fetch » de l'état « vérifié auprès de GitHub », avec un horodatage. Un dépôt n'est jamais déclaré synchronisé du seul fait qu'il possède un remote.
- **Connexion** : OAuth **Device Flow** (adapté aux applications desktop, sans secret client embarqué), ou Personal Access Token fine-grained en alternative. Le token est stocké dans le **coffre sécurisé du système** (Windows Credential Manager).
- **Historique des commits** distant, avec timeline, comparaison local/distant et ouverture sur GitHub. L'historique local reste disponible hors ligne.
- **Pull Requests** (liste, détail, création après confirmation), **Issues** (liste, filtres, détail, création, commentaires, labels, assignation), **GitHub Actions** (exécutions, statuts, logs via l'API).
- **Robustesse** : cache local avec ETag, respect des rate limits (primaires et secondaires), mode hors ligne, gestion des permissions insuffisantes, des dépôts supprimés ou renommés et des tokens expirés ou révoqués.

### 6.5 Terminal Manager

- Terminaux multiples (onglets, splits horizontaux et verticaux), renommage, duplication, changement rapide, organisation par projet.
- Shells détectés automatiquement : PowerShell 5.1, PowerShell 7, CMD, Git Bash et distributions WSL (Windows) ; shell par défaut, bash, zsh et fish (Linux/macOS).
- PTY natif (ConPTY sous Windows) et **xterm.js** : couleurs, Unicode, liens cliquables, recherche dans la sortie, copier/coller, redimensionnement.
- Indicateur de processus actif, code de sortie, nettoyage garanti des processus enfants.
- **Profils par projet** : général, frontend, backend, tests, Git, personnalisé. Chacun a son shell, son dossier de travail et ses variables.
- **Commandes favorites** (`npm run dev`, `go run .`, `go test ./...`, `docker compose up`…) lançables en un clic. Une commande n'est **jamais** exécutée sans consentement explicite, et une commande modifiée redemande confirmation.
- **Restauration** : à la réouverture, les sessions sont recréées (profil, dossier, disposition, historique d'affichage optionnel). Les processus eux-mêmes ne survivent pas à la fermeture de l'application.

### 6.6 Task Manager

Tâches avec statuts (Backlog, Todo, In Progress, Review, Done), priorités, échéances, tags, description Markdown, sous-tâches, récurrence et historique. Vues **liste**, **Kanban** et **calendrier**. Association aux projets, création rapide depuis une fiche projet ou la palette de commandes.

### 6.7 Notes Manager

Notes Markdown globales ou par projet, dossiers, tags, favoris, liens entre notes (`[[Titre]]`), historique des révisions, éditeur avec aperçu, blocs de code colorés, sauvegarde automatique. Une note peut être liée à une tâche ou à un commit.

### 6.8 Snippets

Bibliothèque de fragments de code : nom, langage, description, tags, catégorie, projet associé. Recherche instantanée, coloration syntaxique, copie en un clic, favoris, import/export JSON.

### 6.9 Environment Manager

Détection en lecture seule de Node.js, npm, pnpm, yarn, Go, Rust, Cargo, Python, pip, uv, Java, Maven, Gradle, Docker, Git et WSL : version, chemin, disponibilité. Versions attendues par projet (`.nvmrc`, directive `go`/`toolchain` de `go.mod`, `rust-toolchain.toml`, `.python-version`, `engines`…) et avertissement en cas d'écart. Variables d'environnement par projet, avec des valeurs secrètes masquées et stockées dans le coffre système. **Aucune modification des installations système.**

### 6.10 File Explorer

Arborescence du projet (chargement paresseux, liste virtualisée), recherche et filtrage, fichiers cachés en option, aperçu (texte, code coloré, Markdown, images), ouverture dans l'éditeur externe, copie de chemin, fichiers favoris, **indicateurs d'état Git** sur chaque fichier. Lecture seule : ce n'est pas un IDE.

### 6.11 Recherche globale

Palette accessible par `Ctrl+K` : projets, fichiers, tâches, notes, snippets, commandes favorites, commits, branches, paramètres et actions. Résultats classés par pertinence et fréquence d'usage, filtres par préfixe (`p:` pour les projets, `t:` pour les tâches, `>` pour les commandes…), historique des recherches.

### 6.12 Workspace Manager

Espaces de travail (personnel, professionnel, Go, Web, expérimentations…) qui regroupent projets, terminaux, tâches, notes, raccourcis et disposition de l'interface. Bascule rapide, sauvegarde et restauration.

### 6.13 Notifications

Notifications internes (toasts et centre de notifications) et notifications système optionnelles : opération Git terminée, conflit, tâche à échéance, échec de commande, workflow GitHub terminé, dépôt inaccessible, **nouveaux dépôts découverts par le scan**, mise à jour disponible. Configuration par catégorie et mode « ne pas déranger ».

### 6.14 Extensions (Plugin System)

Architecture d'extensions avec **manifest**, identifiant, version, compatibilité, **permissions explicites** (refusées par défaut), activation/désactivation, configuration et isolation des erreurs. En V1, les modules internes sont exposés comme extensions activables. Le runtime d'extensions tierces isolé (WASM via `wazero`) est prévu **après la V1.0**.

### 6.15 Paramètres

Catégories : General, Appearance, Theme, Editor, Terminal, Git, GitHub, Projects (dont *Discovery*), Notifications, Keyboard Shortcuts, Extensions, Privacy, Storage, Updates, Advanced. Les paramètres sont déclarés par chaque module dans un registre typé. Recherche dans les paramètres, réinitialisation, import/export (sans secrets).

### 6.16 Statistiques et monitoring

Statistiques **locales et informatives** : nombre de projets et de dépôts (par disque), commits, langages, activité Git par projet, tâches terminées, terminaux utilisés. Le temps passé par projet n'est suivi que sur **opt-in**. Monitoring des ressources consommées par l'application et ses processus enfants. Aucune donnée n'est envoyée à l'extérieur.

### 6.17 Langues et traduction

- L'application est **en anglais** : c'est sa langue source et sa langue par défaut.
- **Tout est traduit**, en continu : chaque texte de l'interface, chaque message d'erreur, chaque notification (internes et système), l'installateur et le guide utilisateur. Le **français** est la première traduction livrée.
- Au premier lancement, la langue du système est utilisée si elle est disponible, sinon l'anglais. Changement à tout moment, sans redémarrage, dans *Settings › General*.
- Aucun texte n'est écrit en dur dans le code : la CI bloque tout texte non traduit et toute traduction manquante. Chaque nouvelle fonctionnalité est livrée avec toutes ses traductions.
- Dates, nombres, tailles et durées sont formatés selon la langue choisie. Les termes techniques Git et GitHub (*commit*, *push*, *pull request*…) restent en anglais, selon un glossaire commun.
- Ajouter une langue ne demande que de nouveaux fichiers de traduction, sans modifier le code.

### Règles anti-doublon

Pour éviter les fonctionnalités redondantes, ces règles s'appliquent à toute la conception :

- L'onglet *Files* d'un projet **est** le File Explorer : un seul module.
- Les « notes personnelles » d'une fiche projet **sont** des notes du Notes Manager filtrées par projet.
- L'historique local (Git) et l'historique distant (GitHub) partagent **une seule timeline**, avec une indication de provenance.
- Les statistiques du Dashboard sont des **widgets** alimentés par le module Monitoring, pas un second calcul.
- Toutes les barres de recherche locales utilisent le **même moteur** que la recherche globale.
- *Settings › Extensions* et la page *Extensions* mènent au **même écran**.
- Le « Terminal Git » est un **profil** de terminal, pas un module séparé.
- La découverte GitHub n'est pas un second scan : elle **réutilise** l'inventaire produit par le scan de découverte.

## 7. Captures d'écran

> Les images ci-dessous sont des **emplacements réservés**. Aucune capture réelle n'existe : l'interface n'a pas encore été développée.

| Emplacement | Contenu prévu |
|---|---|
| `[CAPTURE-01 — À VENIR] docs/screenshots/dashboard-dark.png` | Dashboard en thème sombre avec widgets |
| `[CAPTURE-02 — À VENIR] docs/screenshots/discovery-full-pc.png` | Scan de tout l'ordinateur : progression par disque |
| `[CAPTURE-03 — À VENIR] docs/screenshots/projects-list.png` | Liste des projets avec filtres, tags et état Git |
| `[CAPTURE-04 — À VENIR] docs/screenshots/project-git.png` | Onglet Git d'un projet : fichiers modifiés et diff |
| `[CAPTURE-05 — À VENIR] docs/screenshots/github-overview.png` | Page GitHub globale avec états de synchronisation |
| `[CAPTURE-06 — À VENIR] docs/screenshots/terminals-split.png` | Terminaux multiples en split |
| `[CAPTURE-07 — À VENIR] docs/screenshots/tasks-kanban.png` | Vue Kanban des tâches |
| `[CAPTURE-08 — À VENIR] docs/screenshots/command-palette.png` | Palette de commandes et recherche globale |
| `[CAPTURE-09 — À VENIR] docs/screenshots/light-theme.png` | Thème clair |

### Maquette de structure (indicative)

```
┌───────────────────────────────────────────────────────────────────────────┐
│ ◧ Workspace: Perso ▾   │  Projects › nexora › Git        Ctrl+K Rechercher│  ← Topbar
├────┬──────────────────────────────────────────────────────────────────────┤
│ ⌂  │ ┌ Overview  Files  Git  GitHub  Terminals  Tasks  Notes  Deps  ⚙ ┐ │
│ ▣  │ │ Changes (4)            │ internal/app/router.go                  │ │
│ ⎇  │ │  ☑ M router.go         │ - routes := legacyRoutes()              │ │
│ ▶_ │ │  ☐ M go.mod            │ + routes := newRoutes(cfg)              │ │
│ ✓  │ │  ☐ ? notes.md          │                                         │ │
│ ✎  │ │ [Message de commit…]   │                                         │ │
│ {} │ │ [ Commit sur main ]    │                                         │ │
│ ⚙  │ ├────────────────────────┴─────────────────────────────────────────┤ │
│    │ │ ▶ pwsh — nexora  │ ▶ go run . ×                       ⊞ ⊟      │ │
│    │ │ PS D:\dev\nexora> _                                              │ │
├────┴──────────────────────────────────────────────────────────────────────┤
│ ⎇ main ↑2 ↓0 · ● 4 modifiés · GitHub: connecté · Scan D:\ 62 % · ⚠ 1    │  ← Status bar
└───────────────────────────────────────────────────────────────────────────┘
```

## 8. Architecture technique

### 8.1 Vue d'ensemble

```
┌──────────────────────────── Frontend (WebView2) ─────────────────────────────┐
│ React + TypeScript                                                            │
│  app/ (shell, routeur, providers)   features/* (une feature par module)       │
│  TanStack Query (données backend)   Zustand (état UI)   xterm.js (terminaux)  │
│  bindings/ (fonctions et modèles TS générés par Wails depuis Go)              │
└───────────────▲──────────────────────────┬────────────────────────────────────┘
                │ événements (whitelist)    │ appels de méthodes liées (bindings)
┌───────────────┴──────────────────────────▼────────────────────────────────────┐
│ internal/app : couche d'application Wails                                     │
│  services liés (bound) : façade IPC fine, validation, mapping des erreurs     │
│  orchestration inter-modules   pont d'événements → frontend                   │
├───────────────────────────────────────────────────────────────────────────────┤
│ Modules de domaine (paquets Go indépendants, internal/…)                      │
│  discovery  projects  git  github  terminal  knowledge (tasks/notes/snippets) │
│  environments  files  search  workspaces  notifications  plugins  monitoring  │
│  settings  updates                                                            │
├───────────────────────────────────────────────────────────────────────────────┤
│ Infrastructure                                                                │
│  db (SQLite, migrations goose, requêtes sqlc)  process (exécution sécurisée)  │
│  secrets (keyring, masquage)  platform (Windows/Linux/macOS)                  │
├───────────────────────────────────────────────────────────────────────────────┤
│ core : types partagés, identifiants, erreurs, bus d'événements,               │
│        validation de chemins, horloge, logger                                 │
└───────────────────────────────────────────────────────────────────────────────┘
```

### 8.2 Modules et responsabilités

| Module | Paquet | Responsabilité | Ne fait **pas** |
|---|---|---|---|
| **Core** | `internal/core` | Types communs, `AppError`, identifiants (UUIDv7), bus d'événements, validation de chemins, horloge | Aucun accès DB, réseau ou processus |
| **Platform** | `internal/platform` | Disques, chemins système, priorités de processus, spécificités par OS (build tags `_windows.go`, `_linux.go`, `_darwin.go`) | Aucune logique métier |
| **Database** | `internal/db` | Connexion SQLite, migrations goose, requêtes typées sqlc, sauvegardes | Aucune logique métier |
| **Process** | `internal/process` | Exécution de processus non interactifs : args séparés, timeouts, annulation via `context`, sans fenêtre console | Pas de PTY |
| **Secrets** | `internal/secrets` | Coffre système (keyring), type `Secret` masqué, filtre de logs | Ne journalise jamais une valeur |
| **Discovery** | `internal/discovery` | Énumération des disques, parcours parallèle de tout l'ordinateur, exclusions, détection `.git` et marqueurs, scan incrémental, reprise | N'écrit jamais sur le disque analysé |
| **Project Manager** | `internal/projects` | Inventaire, détection de technologies, métadonnées projet | N'exécute pas Git (délègue à `git`) |
| **Git Manager** | `internal/git` | Lecture d'état et opérations Git via le CLI, parsing, parsing d'URL de remotes | Aucun appel à l'API GitHub |
| **GitHub Integration** | `internal/github` | Auth Device Flow, client REST, cache ETag, rate limit, mapping remote ↔ dépôt | N'exécute aucune commande Git |
| **Terminal Manager** | `internal/terminal` | Détection des shells, PTY, sessions, profils, flux de sortie | Ne lance aucune commande sans demande explicite |
| **Tasks / Notes / Snippets** | `internal/knowledge` | CRUD, récurrence, révisions, liens entre entités | — |
| **Environment Manager** | `internal/environments` | Détection des outils, versions attendues, variables par projet | Ne modifie pas le système |
| **File Explorer** | `internal/files` | Listing paresseux, aperçu, surveillance de fichiers | Aucune écriture dans les projets |
| **Search Engine** | `internal/search` | Index FTS5, index de noms de fichiers, agrégation et classement | — |
| **Workspace Manager** | `internal/workspaces` | Workspaces, dispositions, restauration de sessions | — |
| **Notification System** | `internal/notifications` | Abonnement aux événements, règles, persistance, notifications OS | — |
| **Plugin System** | `internal/plugins` | Manifests, permissions, registre, cycle de vie | Aucun code tiers exécuté en V1 |
| **System Monitoring** | `internal/monitoring` | Statistiques, ressources (CPU/RAM) de l'application et de ses enfants | Aucune télémétrie externe |
| **Settings Manager** | `internal/settings` | Registre typé des paramètres, validation, import/export | Ne stocke aucun secret |
| **Update Manager** | `internal/updates` | Vérification, téléchargement et installation des mises à jour signées | — |

### 8.3 Règles de dépendances

- Les dépendances forment un **graphe acyclique**. Go refuse déjà les imports circulaires à la compilation ; les règles de **couches** sont en plus vérifiées en CI (`depguard` / `go-arch-lint`).
- Couches : `core` → infrastructure (`platform`, `db`, `process`, `secrets`) → domaines → `app`.
- Un domaine ne dépend d'un autre que pour ses **types** et seulement dans le sens autorisé (par exemple `github → git` pour `RemoteURL`, `projects → discovery` pour les résultats de scan). Toute orchestration entre domaines vit dans `internal/app`.
- Les réactions croisées (« un commit a été fait → rafraîchir le dashboard, créer une notification, mettre à jour l'index ») passent par le **bus d'événements**.
- Les domaines exposent des **interfaces** consommées par `app`, ce qui permet de les tester avec des implémentations factices.

### 8.4 Communication

| Canal | Usage | Technologie |
|---|---|---|
| Appels de méthodes | Requête/réponse frontend → backend | Méthodes de services liés Wails. Fonctions et modèles TS générés automatiquement. |
| Événements de domaine | Backend interne, puis backend → frontend | Bus interne (canaux Go) et pont `EventsEmit` de Wails (liste blanche d'événements) |
| Flux haut débit | Sortie des terminaux, progression du scan | Événements Wails **regroupés** (lots de 8 à 16 ms) ; repli étudié en ADR : serveur WebSocket local (loopback) authentifié par jeton à usage unique |
| Invalidation | Rafraîchissement des données côté UI | Un événement backend invalide les clés TanStack Query concernées |

### 8.5 Répartition backend / frontend

| Backend Go | Frontend React |
|---|---|
| Système de fichiers, scan des disques, processus, PTY, réseau, base de données, coffre de secrets | Rendu, interactions, navigation, état visuel, disposition des panneaux |
| Validation de toutes les entrées (chemins, identifiants, arguments Git) | Validation de formulaires pour l'UX uniquement, jamais considérée comme fiable |
| Détient les tokens : le frontend n'en voit jamais la valeur | Ne détient aucun secret |
| Cache, index, planification des tâches de fond | Cache de requêtes (TanStack Query), état UI (Zustand) |

> **Point d'attention Wails** : contrairement à Tauri, Wails n'a pas de système de *capabilities* : toute méthode liée est appelable par le frontend. La surface exposée est donc **volontairement minimale**, sans aucune API générique « lire un fichier » ou « exécuter une commande », et chaque méthode valide ses entrées côté Go.

### 8.6 Dépendances spécifiques aux plateformes

| Sujet | Windows (cible V1) | Linux (futur) | macOS (futur) |
|---|---|---|---|
| WebView | WebView2 (Edge/Chromium) | WebKitGTK | WKWebView |
| PTY | ConPTY (Windows 10 1809+) | Unix PTY | Unix PTY |
| Coffre de secrets | Credential Manager | Secret Service (libsecret) | Keychain |
| Scan complet | Disques fixes via `GetLogicalDrives`/`GetDriveType`, attributs OneDrive, priorité E/S basse, MFT/USN en option future | `/` avec exclusion de `/proc`, `/sys`, `/dev`, `/run`, `/snap`, montages réseau | `/` et `/Volumes`, exclusion de `/System`, autorisation « Accès complet au disque » requise |
| Shells | powershell, pwsh, cmd, Git Bash, WSL | `$SHELL`, `/etc/shells` | `$SHELL`, `/etc/shells` |
| Chemins | Insensibles à la casse, `\\?\`, limite de 260 caractères, lecteurs, jonctions | Sensibles à la casse | Généralement insensibles |
| Processus | `HideWindow` / `CREATE_NO_WINDOW`, Job Objects pour l'arbre de processus | Groupes de processus, signaux | Groupes de processus, signaux |
| PATH des outils | Hérité de la session | Hérité | **Non hérité** du shell pour les apps GUI : résolution via le shell de login |
| Installateur | NSIS (généré par Wails), signature Authenticode | AppImage, `.deb`, `.rpm` | `.dmg`, notarisation |

## 9. Stack technique

| Domaine | Choix | Justification |
|---|---|---|
| Langage backend | **Go** (version figée dans `go.mod` / directive `toolchain`) | Compilation rapide, binaire unique, concurrence native (goroutines), excellent outillage |
| Runtime desktop | **Wails** (v3 si stable au démarrage du projet, sinon v2, voir ADR-0002) | Backend Go + WebView natif, bindings TS générés, binaire léger. La v3 est nécessaire pour les fenêtres multiples. |
| Concurrence | goroutines, `context.Context`, `errgroup`, `semaphore` (`golang.org/x/sync`) | Annulation et limitation de concurrence standard |
| Sérialisation | `encoding/json` | Standard |
| Base de données | **SQLite** via `modernc.org/sqlite` (pur Go, sans CGO, FTS5 inclus) | Cross-compilation simple, aucun compilateur C requis |
| Migrations | **goose** (`pressly/goose`), migrations SQL embarquées (`embed.FS`) | Outil de référence en Go, versionné, transactionnel |
| Requêtes | **sqlc** (SQL → code Go typé) | Requêtes vérifiées à la génération, sans ORM |
| Erreurs | type `AppError` + `errors.Is/As`, codes stables exposés au frontend | Erreurs typées et stables pour l'UI |
| Logs | `log/slog` (JSON) + handler de masquage + rotation (`lumberjack`) | Logs structurés, sans secrets |
| Git | **Git CLI** uniquement (porcelaine v2, `-z`), lectures comprises ([ADR-0007](./docs/adr/0007-git-cli-uniquement.md)) | Compatibilité maximale (hooks, credentials, config de l'utilisateur) |
| HTTP | `net/http` + transport de cache ETag ; `google/go-github` envisagé pour les modèles | Contrôle fin du cache, du rate limit et des en-têtes |
| Secrets | `zalando/go-keyring` | Coffre natif multiplateforme |
| PTY | `aymanbagabas/go-pty` (ConPTY + Unix), à valider en ADR | Abstraction multiplateforme |
| Scan de disques | Walker parallèle (`charlievieth/fastwalk` ou implémentation maison sur `os.ReadDir`), API Windows via `golang.org/x/sys/windows` | Parcours rapide de millions de dossiers |
| Surveillance | `fsnotify` (ciblée sur les dépôts connus) | Mises à jour incrémentales |
| Recherche floue | Algorithme de type fzf (`junegunn/fzf/src/algo`) ou `sahilm/fuzzy` | Palette rapide |
| Système | `shirou/gopsutil` | Ressources, arbre de processus, disques |
| Récurrence | `teambition/rrule-go` | Tâches récurrentes |
| Frontend | **React 19 + TypeScript (strict) + Vite** | Écosystème, typage, rapidité de build |
| Styles | **TailwindCSS** + tokens CSS (variables) | Thèmes, cohérence |
| Composants | Radix UI (primitives accessibles) + composants maison | Accessibilité, contrôle total du style |
| Routage | TanStack Router | Routage typé |
| État | **Zustand** (UI) + **TanStack Query** (données backend) | Séparation entre état UI et cache des données |
| Terminal | **xterm.js** (+ addons fit, search, web-links, webgl, unicode11, serialize) | Standard (VS Code) |
| Éditeur / diff | CodeMirror 6 (`@codemirror/merge` pour les diffs) | Léger, extensible |
| Coloration statique | Shiki (chargé à la demande) | Qualité de coloration |
| Markdown | react-markdown + remark-gfm + rehype-sanitize | Rendu sûr |
| Palette | cmdk | Palette de commandes |
| Panneaux | react-resizable-panels | Layouts redimensionnables |
| Listes longues | @tanstack/react-virtual | Virtualisation |
| Glisser-déposer | dnd-kit | Kanban, widgets, sidebar |
| Icônes | Lucide | Jeu cohérent |
| Formulaires | react-hook-form + zod | Validation typée |
| i18n | i18next + ICU, `i18next-parser`, règle ESLint `no-literal-string` ; catalogue Go généré depuis les mêmes fichiers JSON | Anglais par défaut, français traduit, aucun texte en dur, complétude vérifiée en CI |
| Graphiques | Bibliothèque légère (à choisir en ADR, par exemple Recharts ou uPlot) | Statistiques |
| Gestionnaire de paquets JS | pnpm | Rapidité, lockfile strict |
| Extensions futures | `wazero` (runtime WASM pur Go) | Isolation sans CGO |

> Les choix marqués « à valider en ADR » font l'objet d'une décision documentée en Phase 00 ou 02 (`docs/adr/`).

## 10. Structure des dossiers envisagée

> Cette arborescence est une **cible**. Seule une partie existe aujourd'hui (socle Wails, paquets vides, frontend minimal) : la structure réelle est décrite dans [Documentation.md](./Documentation.md#2-structure-du-dépôt).

```
NEXORA/
├── README.md
├── ROADMAP.md
├── CHANGELOG.md
├── CONTRIBUTING.md                # Processus et autorisation de contribution par PR
├── SECURITY.md                    # Politique de divulgation des vulnérabilités
├── LICENSE                        # PolyForm Strict 1.0.0
├── Documentation.md               # Documentation de ce qui est implémenté
├── go.mod / go.sum                # Module Go unique
├── wails.json                     # Configuration Wails (v2) ou build/config.yml (v3)
├── Taskfile.yml                   # Tâches de développement (lint, test, bindings, build)
├── .golangci.yml                  # Linters Go (dont depguard pour les couches)
├── sqlc.yaml                      # Génération des requêtes typées
├── .editorconfig
├── .github/
│   ├── workflows/                 # ci.yml, release.yml, audit.yml
│   ├── ISSUE_TEMPLATE/
│   └── pull_request_template.md
├── cmd/
│   └── nexora/
│       └── main.go                # Point d'entrée : bootstrap Wails
├── internal/                      # Backend Go (non importable hors du module)
│   ├── app/                       # Services liés à Wails, orchestration, pont d'événements
│   ├── core/                      # Erreurs, ids, bus d'événements, chemins, horloge
│   ├── platform/                  # Spécificités OS (fichiers _windows.go, _linux.go, _darwin.go)
│   ├── db/
│   │   ├── migrations/            # 00001_init.sql, … (goose, embarquées)
│   │   ├── queries/               # Requêtes SQL sources pour sqlc
│   │   └── sqlc/                  # Code Go généré (ne pas éditer)
│   ├── process/   secrets/
│   ├── discovery/ projects/  git/  github/  terminal/
│   ├── knowledge/ environments/ files/ search/ workspaces/
│   ├── notifications/ plugins/ monitoring/ settings/ updates/
│   └── testutil/                  # Fabriques de dépôts Git de test, faux services
├── frontend/                      # Frontend React (convention Wails)
│   ├── package.json  pnpm-lock.yaml  vite.config.ts  tsconfig.json  eslint.config.js
│   ├── bindings/                  # Généré par Wails depuis Go (ne pas éditer)
│   └── src/
│       ├── main.tsx
│       ├── app/                   # Shell, routeur, providers, layout, raccourcis
│       ├── shared/                # ui/, hooks/, lib/, styles/, stores/
│       ├── features/              # dashboard, projects, discovery, git, github, terminals,
│       │                          # tasks, notes, snippets, environments, files, search,
│       │                          # workspaces, notifications, extensions, settings, stats
│       ├── locales/               # fr/, en/
│       └── test/                  # Utilitaires de test, mocks des bindings
├── build/                         # Ressources de build Wails : icônes, manifest Windows, NSIS
├── docs/
│   ├── ARCHITECTURE.md  DATABASE.md  SECURITY.md  GITHUB_INTEGRATION.md
│   ├── DISCOVERY.md  TERMINAL.md  PLUGINS.md  DEVELOPMENT.md
│   ├── adr/                       # Architecture Decision Records (0001-…)
│   └── screenshots/
├── e2e/                           # Tests end-to-end (Playwright via CDP WebView2)
└── scripts/                       # Génération de fixtures, vérification d'environnement
```

Chaque paquet contient ses tests unitaires (`*_test.go`) à côté du code. Les tests d'intégration utilisent la build tag `integration`.

## 11. Prérequis

> Ces prérequis s'appliqueront dès la Phase 00 de la roadmap.

**Windows 10 (1809+) / Windows 11**

| Outil | Version | Rôle |
|---|---|---|
| Go | ≥ 1.24 (version figée dans `go.mod`) | Backend |
| Wails CLI | v3 ou v2 selon l'ADR-0002 (`go install …/wails`) | Développement et build |
| WebView2 Runtime | Evergreen (préinstallé sur Windows 11) | Rendu de l'interface |
| Node.js | LTS (≥ 20) | Frontend |
| pnpm | ≥ 9 | Paquets JS |
| Git | ≥ 2.40 | Développement et exécution (le Git CLI est requis à l'exécution) |
| Task | ≥ 3 (`go-task`) | Lancement des tâches de développement |
| sqlc, golangci-lint, goose | Installés via `task tools` | Génération, lint, migrations manuelles |
| NSIS | ≥ 3 (optionnel) | Génération de l'installateur |

Grâce à `modernc.org/sqlite` (pur Go), **aucun compilateur C n'est requis**. La seule exception éventuelle est la bibliothèque PTY, à vérifier en ADR.

**Linux (futur)** : `libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, `libsecret-1`, `gcc` (Wails utilise CGO sous Linux).
**macOS (futur)** : Xcode Command Line Tools.

**À l'exécution**, l'application finale nécessitera uniquement **Git** installé, plus WebView2, que l'installateur fournit s'il est absent.

## 12. Installation de l'environnement de développement

> Procédure cible, applicable une fois la Phase 00 réalisée.

```powershell
# 1. Cloner
git clone <url-du-depot> NEXORA
cd NEXORA

# 2. Outils Go (wails, sqlc, golangci-lint, goose)
task tools

# 3. Dépendances
go mod download
pnpm --dir frontend install

# 4. Vérifier l'environnement
task doctor        # vérifie Go, Wails, Node, pnpm, Git, WebView2
```

## 13. Lancement en développement

```powershell
task dev                  # wails dev : backend Go + Vite avec rechargement à chaud
task dev:web              # Frontend seul dans le navigateur, bindings simulés
task generate             # Régénère sqlc et les bindings TypeScript
```

Variables de développement (fichier `.env.development.local`, jamais commité) :

| Variable | Défaut | Rôle |
|---|---|---|
| `NEXORA_LOG_LEVEL` | `debug` en dev | Niveau `slog` |
| `NEXORA_DATA_DIR` | dossier de données de l'application | Isoler les données de développement |
| `NEXORA_GITHUB_CLIENT_ID` | Client ID de l'OAuth App de développement | Device Flow (le Client ID n'est pas un secret) |
| `NEXORA_DISABLE_UPDATER` | `1` en dev | Désactive la vérification des mises à jour |
| `NEXORA_DISCOVERY_ROOTS` | vide | En dev, limite le scan à des dossiers donnés pour éviter de scanner tout le PC à chaque lancement |

## 14. Compilation

```powershell
task build                 # wails build : binaire release dans build/bin/
task build:installer       # binaire + installateur NSIS
go build ./...             # Vérifie la compilation du backend seul
```

Le Client ID GitHub public et la version sont injectés à la compilation (`-ldflags "-X …"`). Les builds de release officiels seront produits par la CI, signés (Authenticode) et accompagnés des signatures de mise à jour.

## 15. Configuration

| Élément | Emplacement prévu (Windows) | Contenu |
|---|---|---|
| Base de données | `%APPDATA%\NEXORA\data\nexora.db` | Projets, tâches, notes, paramètres… |
| Sauvegardes | `%APPDATA%\NEXORA\backups\` | Copies automatiques de la base |
| Logs | `%LOCALAPPDATA%\NEXORA\logs\` | Logs rotatifs, sans secrets |
| Cache | `%LOCALAPPDATA%\NEXORA\cache\` | Cache GitHub, scrollback, points de reprise du scan |
| Secrets | Windows Credential Manager (`NEXORA/*`) | Tokens GitHub, variables secrètes |

- Les **paramètres utilisateur** sont stockés en base (table `settings`) et exportables en JSON, sans secrets.
- Les paramètres sont **déclarés par chaque module** dans un registre typé (clé, type, défaut, validation, catégorie). L'écran de paramètres est généré à partir de ce registre.
- Paramètres de découverte principaux : mode (`full_computer` par défaut, `selected_roots`), disques inclus et exclus, inclusion des disques amovibles, des lecteurs réseau et de WSL, exclusions, détection des projets sans Git, dépôts imbriqués, fréquence du re-scan complet, priorité du scan.
- Un mode **portable** (données à côté de l'exécutable) est envisagé après la V1.

## 16. Base de données

- **Moteur** : SQLite (`modernc.org/sqlite`), mode WAL, `foreign_keys = ON`, `busy_timeout` configuré.
- **Migrations** : **goose**. Fichiers SQL numérotés (`internal/db/migrations/00001_init.sql`), embarqués dans le binaire via `embed.FS`, appliqués automatiquement au démarrage, chacun dans une transaction, **précédés d'une sauvegarde automatique** (`VACUUM INTO`). Les sections `-- +goose Down` existent pour le développement ; en production, la restauration se fait depuis la sauvegarde.
- **Requêtes** : écrites en SQL et compilées en code Go typé par **sqlc**.
- **Identifiants** : UUIDv7 (`TEXT`), triables chronologiquement, compatibles avec une future synchronisation.
- **Dates** : entiers (millisecondes UTC). Les booléens sont des `INTEGER` contraints (`CHECK (x IN (0,1))`).
- **Sauvegardes** : avant chaque migration, quotidiennement en rotation (7 par défaut), manuellement depuis *Settings › Storage*. Export et import disponibles.
- **Règles de suppression** : retirer un projet de l'application **ne supprime jamais de fichiers sur le disque**. Les données liées (dépôt Git en cache, profils de terminal) sont supprimées en cascade, tandis que les tâches et les notes sont **détachées** (projet mis à `NULL`), sauf si l'utilisateur choisit autre chose. Un projet retiré est mémorisé comme « ignoré » pour ne pas être réimporté au scan suivant.
- **Aucun secret** en base : les tables ne contiennent que des **références** vers le coffre système.

Tables principales : `projects`, `discovery_volumes`, `discovery_roots`, `discovery_exclusions`, `discovery_runs`, `discovery_checkpoints`, `ignored_paths`, `project_technologies`, `workspaces`, `workspace_projects`, `git_repositories`, `git_remotes`, `terminal_profiles`, `terminal_sessions`, `saved_commands`, `tasks`, `task_events`, `notes`, `note_folders`, `note_revisions`, `note_links`, `entity_links`, `snippets`, `snippet_categories`, `tags` (avec des tables de liaison par entité), `notifications`, `settings`, `github_accounts`, `github_repository_cache`, `github_api_cache`, `recent_activity`, `plugin_configurations`, `environment_tools`, `project_env_profiles`, `project_env_vars`, `file_favorites`, `search_history`, `usage_sessions`, et l'index FTS5 `search_index`.

Le schéma détaillé (colonnes, contraintes, index, cascades) figure en **annexe B** de [ROADMAP.md](./ROADMAP.md#annexe-b--schéma-sqlite-de-référence) et sera maintenu dans `docs/DATABASE.md`.

## 17. Configuration GitHub

> Implémenté (Phase 06, MVP) : voir [docs/GITHUB_INTEGRATION.md](./docs/GITHUB_INTEGRATION.md).

**Méthode principale : OAuth Device Flow**

1. L'utilisateur clique sur *Se connecter à GitHub*.
2. L'application obtient un code utilisateur et ouvre `https://github.com/login/device` dans le navigateur système.
3. L'utilisateur saisit le code et autorise l'application.
4. L'application reçoit le token, le stocke dans le **coffre système** et n'en conserve en base qu'une référence.

Cette méthode ne nécessite **aucun secret client** embarqué dans l'application, ce qui la rend adaptée aux applications desktop distribuées.

**Méthode alternative** : Personal Access Token *fine-grained* saisi manuellement, utile en entreprise ou pour restreindre l'accès à certains dépôts.

**Autorisations demandées** (OAuth App) : `repo` (lecture des dépôts privés, PR, issues), `read:org` (dépôts d'organisation), et `workflow` uniquement si l'utilisateur active des actions sur les workflows. Le choix d'une *OAuth App* plutôt qu'une *GitHub App* est expliqué dans l'[ADR-0009](./docs/adr/0009-authentification-github.md) ; `user:email` est aussi demandé (attribution des commits), et les autres scopes ne le sont qu'au besoin.

**Pour les contributeurs** : créer une OAuth App de développement sur GitHub (*Settings › Developer settings › OAuth Apps*), activer *Device Flow*, puis renseigner `NEXORA_GITHUB_CLIENT_ID`.

**Important** : la **détection** des dépôts GitHub sur l'ordinateur ne nécessite **aucune connexion**, car elle repose sur les remotes locaux. La connexion sert à enrichir les informations (visibilité, PR, issues, Actions, état distant). Les opérations `push`/`pull`/`fetch` passent par Git et utilisent **les identifiants Git de l'utilisateur** (Git Credential Manager, clés SSH). Le token GitHub de l'application sert uniquement à l'API REST.

## 18. Sécurité

> Exigences de conception, à implémenter et auditer (Phases 02, 03, 06, 07, 20).

- **Secrets** : tokens dans le coffre système ; jamais en base, jamais dans le frontend, jamais dans les logs. Un handler `slog` de masquage reconnaît les motifs de tokens GitHub (`gh[pousr]_…`, `github_pat_…`) et les URL contenant des identifiants.
- **Surface exposée minimale** : Wails n'ayant pas de système de permissions, aucune méthode générique (fichiers, shell) n'est liée. Chaque méthode est spécifique et valide ses entrées.
- **Scan de l'ordinateur** : strictement en lecture, consentement explicite au premier lancement, aucune donnée transmise, chemins découverts stockés uniquement en local, exclusions modifiables, option « Dossiers choisis » pour les utilisateurs qui ne veulent pas de scan complet.
- **Validation des chemins** : nettoyage, résolution des liens, vérification d'appartenance à un projet connu, refus des traversées (`..`) et des échappements par lien symbolique, gestion des préfixes Windows.
- **Exécution de processus** : `exec.CommandContext("git", args...)` avec des arguments toujours séparés, jamais de chaîne passée à un shell ; séparateur `--` avant les chemins ; refus des références commençant par `-` ; `GIT_TERMINAL_PROMPT=0` ; timeouts.
- **Aucune exécution automatique** : commandes favorites et commandes de démarrage confirmées explicitement ; une modification redemande confirmation.
- **Opérations destructrices** : confirmation avec description des conséquences.
- **Contenu affiché** : Markdown assaini, Content Security Policy stricte, liens externes ouverts dans le navigateur système selon une liste blanche de schémas.
- **Extensions** : permissions explicites refusées par défaut, isolation.
- **Erreurs** : messages utilisateur sans données sensibles, détails techniques masqués dans les logs.
- **Mises à jour** : paquets signés (ed25519), signature vérifiée avant installation.
- **Dépendances** : `govulncheck`, `go-licenses`, `pnpm audit` en CI.

Une politique de divulgation responsable sera publiée dans `SECURITY.md`.

## 19. Performance

Objectifs indicatifs, à mesurer en Phase 20 :

| Indicateur | Objectif |
|---|---|
| Démarrage à froid jusqu'à l'interface utilisable | < 2 s (indépendant du scan) |
| Premier scan complet d'un disque SSD de 500 Go (~1 M de dossiers) | < 5 min en priorité basse, interface fluide pendant tout le scan |
| Re-scan incrémental des dépôts connus (300 dépôts) | < 30 s |
| Liste de 500 projets : rendu et filtrage | < 100 ms par interaction |
| Rafraîchissement du statut Git d'un dépôt moyen | < 300 ms |
| Mémoire au repos (5 projets ouverts, 3 terminaux) | < 250 Mo (WebView incluse) |
| Latence de frappe dans un terminal | Imperceptible (< 16 ms côté application) |

Moyens : parcours parallèle à concurrence bornée et **élagage** des sous-arbres (exclusions, arrêt dans les dépôts trouvés), points de reprise, indexation incrémentale, cache, pagination, virtualisation des listes, chargement différé, traitements asynchrones, debouncing, surveillance de fichiers ciblée, file de priorité pour les statuts Git (projets visibles d'abord), requêtes GitHub conditionnelles (ETag), nettoyage périodique du cache.

## 20. Tests

> Stratégie prévue. Seuls quelques tests du socle existent (voir [Documentation.md](./Documentation.md#9-tests)).

| Niveau | Outils | Portée |
|---|---|---|
| Unitaires Go | `go test`, `testify`, tests en table, **fuzzing natif** (`go test -fuzz`), golden files | Parsers Git, URL de remotes, validation de chemins, règles d'exclusion, détection de technologies, récurrence |
| Intégration Go | Build tag `integration`, dépôts Git temporaires générés, SQLite temporaire, `httptest` pour GitHub, arborescences synthétiques pour le scan | Opérations Git réelles, migrations goose, client GitHub simulé, PTY, scan complet |
| Concurrence | `go test -race` systématique | Bus d'événements, jobs, scan parallèle, terminaux |
| Sécurité | Tests dédiés, `govulncheck`, `gosec`, `pnpm audit` | Traversées, injection d'arguments, masquage des secrets |
| Frontend | Vitest, Testing Library, mocks des bindings Wails | Composants, hooks, pages, états d'erreur et de chargement |
| End-to-end | Playwright connecté à WebView2 via CDP (application réelle), scénarios sur données de test | Parcours utilisateurs complets |
| Performance | Benchmarks `testing.B`, `pprof`, jeux de données synthétiques | Scan, statut Git, recherche, rendu de listes |
| Qualité | `golangci-lint` (dont `depguard`, `errcheck`, `govet`, `staticcheck`), `gofumpt`, ESLint, Prettier, `tsc --noEmit` | Bloquant en CI |

```powershell
task test                 # go test -race ./... + vitest
task test:integration     # go test -tags=integration ./...
task test:e2e             # Tests end-to-end
task lint                 # golangci-lint + ESLint + Prettier + tsc
```

## 21. Roadmap

La roadmap complète (24 phases, identifiants de tâches, priorités, estimations, critères d'acceptation) est disponible dans **[ROADMAP.md](./ROADMAP.md)**.

| Jalon | Contenu principal |
|---|---|
| **Prototype** | Shell d'application, base SQLite et goose, scan de tout l'ordinateur (version de base), liste des projets, terminal PowerShell, statut Git en lecture |
| **MVP** | Découverte complète, incrémentale et reprenable ; Project Manager ; Git quotidien ; terminaux multiples ; connexion GitHub et page GitHub globale ; dashboard de base |
| **Beta** | PR, issues, Actions, merge/rebase/conflits, tâches, notes, snippets, environnements, fichiers, recherche globale, workspaces, notifications |
| **Release Candidate** | Statistiques, extensions internes, paramètres complets, audit de sécurité, performance, tests, packaging, mises à jour |
| **V1.0** | Version stable, signée, documentée, utilisable au quotidien sous Windows |
| **Versions futures** | Extensions tierces, scan NTFS accéléré, GitLab, Bitbucket, Docker, bases de données, client API, IA, Linux et macOS |

## 22. Contribution

> Le projet n'accepte pas encore de contributions de code : le socle est en cours de construction. Les retours sur la conception sont les bienvenus via les issues.

Processus prévu :

1. Choisir une tâche dans [ROADMAP.md](./ROADMAP.md) par son identifiant (par exemple `GIT-012`) et vérifier ses dépendances.
2. Créer une branche `feat/GIT-012-stage-files` depuis `main`.
3. Implémenter avec des tests, en respectant la *Définition de terminé* de la phase.
4. Ouvrir une Pull Request qui référence l'identifiant de tâche ; la CI doit être verte.
5. Cocher la tâche dans `ROADMAP.md` **dans la même PR**.

La [licence](./LICENSE) n'autorise pas la modification : la Pull Request est **le seul moyen** de modifier le logiciel, grâce à l'autorisation supplémentaire décrite dans [CONTRIBUTING.md](./CONTRIBUTING.md). En soumettant une contribution, vous accordez au titulaire le droit de l'intégrer et de la distribuer.

La documentation de ce qui est réellement implémenté se trouve dans [Documentation.md](./Documentation.md).

## 23. Conventions de développement

**Général**
- Commits : [Conventional Commits](https://www.conventionalcommits.org/fr/v1.0.0/) avec le module en portée (`feat(git): ...`, `fix(discovery): ...`), en français, à l'impératif.
- Branches : `feat/…`, `fix/…`, `docs/…`, `refactor/…`, `chore/…`, `security/…`.
- Vérification de sécurité (secrets, contenu indexé, analyse statique) avant chaque commit.
- `Documentation.md` mis à jour dans le même commit que tout changement de comportement.
- Toute décision d'architecture significative fait l'objet d'un ADR dans `docs/adr/`.
- Pas de `TODO` sans identifiant de tâche associé.

**Go**
- `gofumpt` et `golangci-lint` obligatoires ; `go vet` et `go test -race` en CI.
- Tout appel potentiellement long prend un `context.Context` en premier paramètre ; annulation respectée.
- Aucune goroutine sans propriétaire : chaque goroutine a un mécanisme d'arrêt (`context`, `errgroup`).
- Erreurs enveloppées avec `%w` et converties en `AppError` (code stable) à la frontière `app`.
- Pas de `panic` hors initialisation ; récupération (`recover`) à la frontière des services liés.
- Interfaces définies côté consommateur ; dépendances injectées par constructeur, sans état global mutable.
- Toute exécution de processus passe par `internal/process`, tout SQL par `sqlc`, tout schéma par une migration goose.
- Les services liés à Wails restent **fins** : validation, puis appel d'un service de domaine.

**TypeScript / React**
- `strict: true`, aucun `any` non justifié.
- Structure par *feature* ; `shared/` uniquement pour le code réellement partagé.
- Données backend via TanStack Query, état UI via Zustand, sans duplication entre les deux.
- Les appels backend passent exclusivement par `frontend/bindings/` (généré) enveloppé dans `shared/lib/ipc`.
- Composants accessibles : navigation clavier, rôles ARIA, contraste.
- Aucun texte d'interface en dur : clés de traduction rédigées en anglais et traduites en français dans le même commit.
- Le backend Go ne renvoie jamais de phrase destinée à l'utilisateur, seulement des codes et des paramètres que le frontend traduit.

## 24. Gestion des versions

- **SemVer** : `MAJEUR.MINEUR.CORRECTIF`. Pré-versions : `-alpha.N` (Prototype/MVP), `-beta.N`, `-rc.N`.
- Tags Git `vX.Y.Z`. `CHANGELOG.md` généré depuis les commits conventionnels (git-cliff ou release-please, à décider).
- La **version du schéma de base** (version goose) est indépendante de la version de l'application.
- Canaux de mise à jour : `stable` et `beta`.

## 25. Licence

Le projet est distribué sous la **[PolyForm Strict License 1.0.0](./LICENSE)**, une licence standard publiée par le [PolyForm Project](https://polyformproject.org/licenses/strict/1.0.0), complétée par une autorisation de contribution décrite dans [CONTRIBUTING.md](./CONTRIBUTING.md).

- ✅ utiliser le logiciel à des fins **non commerciales** (usage personnel, études, loisirs, recherche, organisations à but non lucratif, établissements d'enseignement, administrations) ;
- ✅ consulter et étudier le code source ;
- ✅ créer un fork et le modifier **uniquement** pour proposer une Pull Request (autorisation de [CONTRIBUTING.md](./CONTRIBUTING.md)) ;
- ❌ modifier le logiciel ou créer des travaux dérivés en dehors d'une Pull Request ;
- ❌ distribuer le logiciel, modifié ou non ;
- ❌ usage commercial sans licence commerciale accordée par écrit par le titulaire.

Toute autre utilisation nécessite un accord écrit du titulaire, à demander via les issues. Il ne s'agit pas d'une licence open source au sens de l'OSI.

## 26. Avertissements

- **Aucune fonctionnalité n'est disponible.** Ce document décrit un produit en conception.
- Les captures d'écran sont des **emplacements réservés**.
- Les objectifs de performance sont des **cibles**, pas des mesures.
- Les estimations de la roadmap sont **indicatives** et ne constituent pas des engagements de délai.
- Le **scan de tout l'ordinateur** lira la structure de tous les disques locaux (en lecture seule) ; il pourra être limité à des dossiers choisis.
- Le support **Linux et macOS** est prévu dans l'architecture mais **pas garanti** avant une version ultérieure à la V1.0.
- Le **système d'extensions tierces** ne sera pas disponible en V1.0 ; seules les fondations et les modules internes le seront.
- L'application **ne modifiera jamais** les fichiers des projets découverts sans action explicite de l'utilisateur (opérations Git demandées).
- Les fonctionnalités GitHub dépendent de l'API GitHub, de ses limites et de ses conditions d'utilisation.

## 27. Risques identifiés

| Risque | Impact | Mitigation prévue |
|---|---|---|
| Durée et coût du scan de tous les disques (millions de dossiers, HDD, antivirus) | Lenteur, machine ralentie | Priorité CPU/E/S basse, élagage agressif, concurrence bornée, pause et reprise, points de reprise, scan NTFS accéléré en version future |
| Fichiers cloud (OneDrive), lecteurs réseau, `\\wsl$` | Téléchargements involontaires, blocages | Attributs « à la demande » détectés et ignorés, réseau et WSL exclus par défaut, timeouts par dossier |
| Perception d'intrusion du scan complet | Méfiance des utilisateurs | Écran de consentement, lecture seule, données locales, mode « Dossiers choisis » |
| Particularités de ConPTY (redimensionnement, séquences, anciens Windows 10) | Terminaux instables | Prototype précoce, version minimale de Windows documentée |
| Débit des événements Wails pour la sortie des terminaux | Latence, saccades | Regroupement par lots, mesures dès le Prototype, repli WebSocket local authentifié (ADR) |
| Maturité de Wails v3 (fenêtres multiples) vs limites de la v2 | Fonctionnalités de fenêtres secondaires | ADR-0002, fenêtres secondaires reportées si v2 |
| Absence de mécanisme de permissions dans Wails | Surface d'attaque IPC | Méthodes liées minimales et spécifiques, validation systématique, revue de sécurité |
| Prompts d'identifiants Git bloquants (HTTPS, passphrase SSH) | Opérations figées | `GIT_TERMINAL_PROMPT=0`, timeouts, annulation, délégation au Git Credential Manager |
| Rate limits GitHub avec des centaines de dépôts découverts | Données incomplètes | ETag, cache, priorisation, synchronisation manuelle, affichage du quota |
| Nombre de contextes WebGL limité dans WebView2 | Terminaux non rendus | Addon WebGL uniquement pour les terminaux visibles, repli canvas/DOM |
| Coût et réputation de la signature de code (SmartScreen) | Avertissements à l'installation | Budget certificat ou Azure Trusted Signing anticipé en Phase 22 |
| Dérive du périmètre | V1.0 jamais livrée | Jalons stricts, priorités P0 à P3, fonctionnalités avancées en versions futures |

---

<sub>NEXORA : nom provisoire. Document de conception.</sub>
