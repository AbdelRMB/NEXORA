# NEXORA

> **Le centre de contrôle de tous vos projets de développement.**
> Projets, dépôts Git, GitHub, terminaux, tâches, notes et environnements : tout est réuni dans une seule application desktop rapide, locale et sécurisée.

> [!NOTE]
> **Statut du projet : version préliminaire, avant la 1.0.**
> NEXORA est écrit en **Rust, avec une interface native écrite avec GPUI, sans WebView** ([ADR-0011](./docs/adr/0011-migration-rust-skia.md), [ADR-0012](./docs/adr/0012-interface-gpui.md)). Les fonctions prévues pour la 1.0 sont en place (section 5). Il reste des essais sur d'autres ordinateurs et la signature de l'installateur. Le détail de ce qui existe est dans [Documentation.md](./Documentation.md).

![Le tableau de bord de NEXORA](./docs/screenshots/dashboard-fr.png)

| | |
|---|---|
| **Version** | Pré-version `0.1.0-alpha` ; voir [CHANGELOG.md](./CHANGELOG.md) |
| **Plateforme cible initiale** | Windows 10 (1809+) et Windows 11 |
| **Plateformes futures** | Linux et macOS (architecture prévue dès le départ) |
| **Stack** | Rust · GPUI (interface native, sans WebView) · SQLite |
| **Licence** | [PolyForm Strict 1.0.0](./LICENSE) : usage non commercial, modification par Pull Request uniquement (voir [Licence](#25-licence)) |
| **Guide utilisateur** | [En français](./docs/user/fr/README.md) · [in English](./docs/user/en/README.md) |
| **Documentation** | [Documentation.md](./Documentation.md) |
| **Roadmap** | [ROADMAP.md](./ROADMAP.md) |

---

## Sommaire

1. [Présentation](#1-présentation)
2. [Vision](#2-vision)
3. [Problème résolu](#3-problème-résolu)
4. [Objectifs](#4-objectifs)
5. [État des fonctionnalités](#5-état-des-fonctionnalités)
6. [Description des fonctionnalités](#6-description-des-fonctionnalités)
7. [Captures d'écran](#7-captures-décran)
8. [Architecture technique](#8-architecture-technique)
9. [Stack technique](#9-stack-technique)
10. [Structure des dossiers](#10-structure-des-dossiers)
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

NEXORA **n'est pas un IDE**. Son éditeur intégré suffit pour retoucher un fichier sans quitter l'application ; pour le reste, il ouvre l'éditeur de code habituel au bon endroit.

## 2. Vision

Devenir l'application que le développeur ouvre **en premier le matin**, et qui répond immédiatement à trois questions :

1. **Où en sont mes projets ?** Modifications non commitées, commits non poussés, branches en retard, CI en échec.
2. **Qu'est-ce que je dois faire ?** Tâches en cours ou en retard, PR en attente.
3. **Comment je reprends le travail ?** Restauration du workspace : projets, terminaux, disposition.

| Principe | Traduction concrète |
|---|---|
| **Centralisation utile** | Chaque fonctionnalité doit éviter un changement d'application. Aucune fonctionnalité « vitrine ». |
| **Rapidité** | Fenêtre affichée en moins d'une seconde. Aucune opération bloquante dans l'interface : tout est asynchrone. |
| **Local-first** | Toutes les données restent locales (SQLite). Aucune télémétrie. GitHub est une source optionnelle. |
| **Sécurité par défaut** | Tokens dans le coffre du système, aucune exécution automatique de commande, confirmations explicites. |
| **Modularité** | Crates Rust isolés, communication par événements. Les dépendances circulaires sont refusées par Cargo, les couches vérifiées en CI. |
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

- Remplacer un IDE : pas de débogueur ni d'outils propres à un langage au-delà de ce que donnent les serveurs de langage installés.
- Collaboration en temps réel et serveur de synchronisation : le partage passe par un dossier chiffré.
- Modification depuis NEXORA sur d'autres forges que GitHub (GitLab et Bitbucket : lecture seule).
- Catalogue d'extensions tierces : une extension s'installe depuis un fichier signé.
- Modification des installations système : le gestionnaire d'environnements **observe**, il n'installe rien.

## 5. État des fonctionnalités

Ce tableau est la **source de vérité** sur l'état réel du logiciel. Il est mis à jour à chaque livraison.

Légende : ✅ Implémentée · 🧪 Expérimentale · 🚧 En cours · 📋 Prévue · 🔭 Future (après V1.0)

### Fonctionnalités implémentées

> Le socle de l'application, la découverte et la gestion des projets, Git, GitHub et les terminaux sont en place ; les tâches, les notes, les snippets, les fichiers des projets, les environnements, la recherche, les espaces de travail, les statistiques et les modules désactivables sont disponibles.

| Module | Fonctionnalité | Statut |
|---|---|---|
| Fondations | Application Rust native (GPUI), base SQLite, migrations, installateur NSIS, CI | ✅ |
| Mises à jour | Mises à jour automatiques signées depuis le serveur du projet (pas de GitHub) : téléchargement en arrière-plan, installation et redémarrage en un clic après une sauvegarde, canal stable ou bêta | ✅ |
| Sauvegardes | Sauvegarde quotidienne de la base de NEXORA (7 gardées), sauvegarde manuelle, restauration en un clic, vérification de la base | ✅ |
| Cœur de l'application | Erreurs à codes stables, événements vers l'interface, logs sans secrets, exécution sécurisée de programmes, coffre de secrets du système, tâches de fond (pause, annulation), paramètres enregistrés en base, sauvegarde de la base avant mise à jour | ✅ |
| Design System | Thèmes sombre/clair, couleur d'accent, composants, shell d'application (barre latérale personnalisable, panneaux redimensionnables, barre de statut), raccourcis clavier | ✅ |
| Langues | Interface en anglais, traduction française complète, changement à chaud, aucun texte en dur (vérifié en CI) | ✅ |
| Découverte | Recherche automatique des dépôts GitHub de tout l'ordinateur à chaque lancement (lecture seule, priorité basse), bouton pour relancer la recherche, ajout manuel d'un dossier, suppression d'un projet de l'ordinateur (Corbeille, confirmation), clones multiples, projets disparus ; exclusions personnalisées, vérification et surveillance des dépôts en arrière-plan, scan planifié et régulé, sous-modules, monorepos, langage principal | ✅ |
| Projets | Liste des projets avec recherche floue, filtres, tris, regroupements, cartes et vues sauvegardées ; tags, archivage, ouverture dans l'éditeur ou l'Explorateur, déplacement dans le dossier des dépôts, vue projet ; liste des projets (langage, branche, état Git, dépôt GitHub, clones), favoris épinglés dans la barre latérale | ✅ |
| Git | Onglet Git d'un projet : modifications, diff coloré, stage, commit (brouillon, amend, avertissements, message rédigé par Gemini ✨ avec votre clé), fetch, pull, push, historique avec recherche, branches (Ctrl+Maj+B), stashes ; tableau de tous les dépôts avec fetch groupé ; statuts lus en arrière-plan par ordre de priorité | ✅ |
| Terminal | Plusieurs terminaux en onglets et en splits (PowerShell, invite de commandes, Git Bash, WSL, shell personnalisé) dans le panneau inférieur, la vue *Terminals* et la vue projet ; profils, commandes enregistrées lancées après consentement, recherche dans la sortie, restauration au démarrage ; processus nettoyés à la fermeture | ✅ |
| GitHub | Connexion par le navigateur, tous les dépôts GitHub de l'ordinateur avec leur synchronisation vérifiée, vue façon GitHub Desktop, cloner et créer dans un dossier commun, publier, forker | ✅ |
| Recherche | Palette (Ctrl+K) : commandes, commandes enregistrées, projets et snippets, préfixes `>`, `p:` et `s:`, choix récents en tête | ✅ |
| Notifications | Toasts quand une opération Git, une commande ou la recherche de projets se termine ou échoue, conflits, connexion GitHub expirée ; rafales regroupées, bouton vers l'élément concerné | ✅ |
| Paramètres | Recherche dans tous les paramètres, sections Git, Confidentialité (effacement de l'historique) et Avancé (niveau de log, dossiers), apparence (thème, accent, échelle de l'interface, taille du texte, densité, transparence Mica, barre latérale et panneaux), réinitialisation de chaque paramètre | ✅ |

### Fonctionnalités expérimentales

> Disponible, désactivée par défaut :
> - Intégration du shell (*Settings › Terminal*) : réussite ou échec de chaque commande dans le terminal, navigation entre elles, dossier courant suivi, notification des commandes longues. Automatique avec PowerShell et Git Bash ; à installer à la main pour bash et zsh sous WSL, où elle n'a pas été essayée.

### Par jalon

| Module | Fonctionnalité | Statut | Jalon | Priorité |
|---|---|---|---|---|
| Découverte | Vérification et surveillance des dépôts connus, scan planifié, exclusions modifiables dans les paramètres | ✅ | MVP | Essentielle |
| Projets | Inventaire, fiche projet, favoris, tags, filtres | ✅ | MVP | Essentielle |
| Git | Status, diff, stage, commit, push, pull, fetch, branches, stash, historique | ✅ | MVP | Essentielle |
| Git | Assistant de conflits, comparaison de branches, tags, création d'un dépôt | ✅ | Beta | Importante |
| Git | Merge avec aperçu (commits, fichiers, conflits prévus), squash, `--no-ff` | ✅ | Beta | Importante |
| Git | Rebase avec aperçu (commits rejoués, premier conflit prévu, push forcé), passer un commit | ✅ | Beta | Importante |
| Git | Reset soft, mixed ou hard avec aperçu (commits retirés, fichiers concernés) | ✅ | Beta | Secondaire |
| Git | Graphe des branches dans l'historique, branches au choix, lignes liées à un commit | ✅ | Beta | Importante |
| GitHub | Connexion (Device Flow), page GitHub globale, état de synchronisation | ✅ | MVP | Essentielle |
| GitHub | Pull Requests : liste, détail (conversation, commits, fichiers modifiés, checks), création après confirmation | ✅ | Beta | Importante |
| GitHub | Issues : liste, filtres, détail, création après confirmation, commentaires, labels, assignation, fermeture et réouverture | ✅ | Beta | Importante |
| GitHub | Actions : exécutions, filtres, jobs et étapes, logs, relance et annulation après confirmation, lancement manuel d'un workflow, notification après un push, artefacts, caches, secrets, variables et environnements, éditeur de workflows avec vérification | ✅ | Beta | Importante |
| GitHub | Commits distants | ✅ | Beta | Importante |
| GitHub | Administration d’un dépôt : réglages, archivage, transfert, suppression, collaborateurs et équipes, protection des branches, webhooks, clés de déploiement, GitHub Pages, étoiles et suivi | ✅ | Beta | Importante |
| Terminaux | Terminaux multiples, onglets, splits, profils, terminaux par projet | ✅ | Prototype → MVP | Essentielle |
| Dashboard | Widgets (récents, favoris, Git, terminaux, raccourcis, découverte), personnalisation | ✅ | MVP | Importante |
| Dashboard | Widgets tâches, notes épinglées, notifications et GitHub, galerie, préréglages, statistiques | ✅ | Beta → RC | Importante |
| Tâches | Liste, Kanban, calendrier, détail, sous-tâches, récurrence, étiquettes, corbeille, vues enregistrées, création rapide, rappels, liens vers notes, commits et issues | ✅ | Beta | Importante |
| Notes | Markdown, aperçu, dossiers, liens entre notes, historique, corbeille, export et import Markdown, liens vers les tâches, les projets et les commits | ✅ | Beta | Importante |
| Snippets | Bibliothèque, coloration, langage deviné, catégories, copie depuis la palette, import/export, variables ✅ | ✅ | Beta | Secondaire |
| Environnements | Détection d'outils et de leurs versions, gestionnaires de versions, variables du système et par projet | ✅ | Beta | Secondaire |
| Fichiers | Arborescence, aperçu, état Git, recherche, favoris | ✅ | Beta | Importante |
| Éditeur | Modification des fichiers texte, coloration, curseurs multiples, rechercher et remplacer, `.editorconfig`, marge Git, onglets, deux volets, `tree-sitter`, problèmes, complétion, navigation et renommage par les serveurs de langage (LSP) ✅ | ✅ | Beta | Importante |
| Recherche | Palette multi-sources : commandes, commandes enregistrées, projets, snippets | ✅ | MVP | Importante |
| Recherche | Fichiers, tâches, notes, commits, branches, paramètres, outils, pull requests et issues déjà lues ; page de recherche avec filtres | ✅ | Beta | Importante |
| Workspaces | Espaces de travail, sauvegarde et restauration de disposition, raccourcis, export et import | ✅ | Beta | Importante |
| Notifications | Toasts des opérations Git, des commandes, de GitHub et de la découverte, regroupés | ✅ | MVP | Importante |
| Notifications | Centre de notifications, préférences, notifications système, ne pas déranger | ✅ | Beta | Importante |
| Extensions | Manifest, permissions, modules internes activables | ✅ | RC | Secondaire |
| Statistiques | Statistiques locales, monitoring des ressources | ✅ | RC | Secondaire |
| Paramètres | Recherche, sections Git, Confidentialité et Avancé, apparence complète, réinitialisation par paramètre | ✅ | MVP | Essentielle |
| Paramètres | Raccourcis modifiables, notifications, stockage | ✅ | Beta | Essentielle |
| Paramètres | Export et import des paramètres, réinitialisation par section ou complète | ✅ | RC | Essentielle |
| Mises à jour | Mise à jour signée intégrée | ✅ | RC | Essentielle |
| Extensions tierces | Installation depuis un fichier signé, exécution isolée (WASM), permissions, SDK | ✅ | V1.x | Future |
| Extensions tierces | Catalogue | 🔭 | V1.x | Future |
| GitHub | GitHub Enterprise Server et `*.ghe.com`, un serveur à la fois | ✅ | V1.x | Future |
| Git, Terminal | Résumé d'un commit et explication d'une sortie de terminal par Gemini, avec votre clé et votre accord | ✅ | V2+ | Future |
| Outils | Client API : requêtes HTTP par projet, variables, import OpenAPI | ✅ | V2+ | Future |
| Outils | Docker : conteneurs par projet Compose, images, journaux | ✅ | V2+ | Future |
| Outils | Kubernetes : contextes, pods, journaux (lecture seule) | ✅ | V2+ | Future |
| Forges | GitLab (gitlab.com et serveurs) et Bitbucket Cloud : merge requests, issues, pipelines (lecture seule) | ✅ | V2+ | Future |
| Données | Synchronisation de plusieurs ordinateurs et partage en équipe par un dossier chiffré | ✅ | V2+ | Future |
| Outils | Bases de données : SQLite, PostgreSQL, MySQL et MariaDB | ✅ | V2+ | Future |
| Plateformes | Support officiel Linux et macOS | 🔭 | V1.x | Future |

Le détail complet (identifiants de tâches, priorités P0 à P3, complexité, critères d'acceptation) est dans [ROADMAP.md](./ROADMAP.md).

## 6. Description des fonctionnalités

> Ce que fait chaque module, dans son intention d'ensemble. L'état réel est dans la [section 5](#5-état-des-fonctionnalités) et le détail dans [Documentation.md](./Documentation.md) ; le mode d'emploi est dans le [guide utilisateur](./docs/user/fr/README.md).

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

La recherche est en lecture seule, ses résultats restent sur l'ordinateur et rien n'est envoyé. Le mode et les exclusions se changent dans *Settings › Projects*.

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
- **Vue projet** avec des onglets qui partagent le même contexte : *Overview, Files, Git, Terminals, Tasks, Notes, Dependencies, Requests, Settings* (GitHub a sa propre section).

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
- **Connexion** : OAuth **Device Flow** (adapté aux applications desktop, sans secret client embarqué), seule méthode proposée (aucun jeton ni mot de passe saisi dans l'application). Le token est stocké dans le **coffre sécurisé du système** (Windows Credential Manager).
- **Historique des commits** distant, avec timeline, comparaison local/distant et ouverture sur GitHub. L'historique local reste disponible hors ligne.
- **Pull Requests** (liste, détail, création après confirmation), **Issues** (liste, filtres, détail, création, commentaires, labels, assignation), **GitHub Actions** (exécutions, statuts, logs via l'API).
- **Robustesse** : cache local avec ETag, respect des rate limits (primaires et secondaires), mode hors ligne, gestion des permissions insuffisantes, des dépôts supprimés ou renommés et des tokens expirés ou révoqués.

### 6.5 Terminal Manager

- Terminaux multiples (onglets, splits horizontaux et verticaux), renommage, duplication, changement rapide, organisation par projet.
- Shells détectés automatiquement : PowerShell 5.1, PowerShell 7, CMD, Git Bash et distributions WSL (Windows) ; shell par défaut, bash, zsh et fish (Linux/macOS).
- PTY natif (ConPTY sous Windows) et émulateur `alacritty_terminal` : couleurs, Unicode, liens cliquables, recherche dans la sortie, copier/coller, redimensionnement.
- Indicateur de processus actif, code de sortie, nettoyage garanti des processus enfants.
- **Profils par projet** : général, frontend, backend, tests, Git, personnalisé. Chacun a son shell, son dossier de travail et ses variables.
- **Commandes favorites** (`npm run dev`, `cargo run`, `cargo test`, `docker compose up`…) lançables en un clic. Une commande n'est **jamais** exécutée sans consentement explicite, et une commande modifiée redemande confirmation.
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

Arborescence du projet (chargement paresseux, liste virtualisée), recherche et filtrage, fichiers cachés en option, aperçu (texte, code coloré, Markdown, images), ouverture dans l'éditeur externe, copie de chemin, fichiers favoris, **indicateurs d'état Git** sur chaque fichier. Un fichier texte se modifie dans l'éditeur intégré ; rien d'autre n'est écrit dans le projet.

### 6.11 Recherche globale

Palette accessible par `Ctrl+K` : projets, fichiers, tâches, notes, snippets, commandes favorites, commits, branches, paramètres et actions. Résultats classés par pertinence et fréquence d'usage, filtres par préfixe (`p:` pour les projets, `t:` pour les tâches, `>` pour les commandes…), historique des recherches.

### 6.12 Workspace Manager

Espaces de travail (personnel, professionnel, Rust, Web, expérimentations…) qui regroupent projets, terminaux, tâches, notes, raccourcis et disposition de l'interface. Bascule rapide, sauvegarde et restauration.

### 6.13 Notifications

Notifications internes (toasts et centre de notifications) et notifications système optionnelles : opération Git terminée, conflit, tâche à échéance, échec de commande, workflow GitHub terminé, dépôt inaccessible, **nouveaux dépôts découverts par le scan**, mise à jour disponible. Configuration par catégorie et mode « ne pas déranger ».

### 6.14 Extensions (Plugin System)

Architecture d'extensions avec **manifest**, identifiant, version, compatibilité, **permissions explicites** (refusées par défaut), activation/désactivation, configuration et isolation des erreurs. En V1, les modules internes sont exposés comme extensions activables. Une extension tierce s'installe depuis un fichier signé et s'exécute isolée (WebAssembly, `wasmi`), avec les seules permissions que l'utilisateur a acceptées ([docs/PLUGINS.md](./docs/PLUGINS.md)).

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

Prises par `cargo xtask screenshots` sur des projets inventés.

| | |
|---|---|
| ![Liste des projets](./docs/screenshots/projects-fr.png) Liste des projets, avec leur état Git | ![Onglet Git](./docs/screenshots/git-fr.png) Onglet Git d'un projet |
| ![Onglet Fichiers](./docs/screenshots/files-fr.png) Fichiers et éditeur | ![Terminaux](./docs/screenshots/terminals-fr.png) Terminaux d'un projet |
| ![Tâches](./docs/screenshots/tasks-fr.png) Tableau des tâches | ![Palette](./docs/screenshots/palette-fr.png) Palette de commandes et recherche |
| ![Thème clair](./docs/screenshots/light-fr.png) Thème clair | |

## 8. Architecture technique

> Architecture de l'application ; le détail de ce qui est implémenté est dans [Documentation.md](./Documentation.md#3-architecture) ([ADR-0011](./docs/adr/0011-migration-rust-skia.md), [ADR-0012](./docs/adr/0012-interface-gpui.md)).

### 8.1 Vue d'ensemble

Un seul processus, un seul langage, **aucune WebView** : l'interface est écrite avec **GPUI**, le framework de l'éditeur Zed, et dessinée par la carte graphique (Direct3D 11 sous Windows).

```
┌──────────────────────── Interface native (nexora-app::views) ─────────────────────────┐
│ Vues : dashboard, projets, Git, GitHub, terminaux, paramètres…                         │
│ nexora-widgets (composants écrits dans le projet)   nexora-ui (thème, textes traduits, │
│ raccourcis, état de la fenêtre, tests)   GPUI (rendu, mise en page, saisie, focus,     │
│ accessibilité AccessKit, animations ; Direct3D 11 sous Windows)                         │
└───────────────▲──────────────────────────────┬────────────────────────────────────────┘
                │ événements du bus             │ appels de fonctions (services)
┌───────────────┴──────────────────────────────▼────────────────────────────────────────┐
│ nexora-app::services : orchestration entre domaines, validation, tâches de fond       │
├────────────────────────────────────────────────────────────────────────────────────────┤
│ Domaines : discovery · projects · git · github · terminal · tasks, notes, snippets,    │
│ environments, files, search, workspaces, notifications, plugins, monitoring            │
├────────────────────────────────────────────────────────────────────────────────────────┤
│ Infrastructure : db (rusqlite, migrations) · process (sans shell,                      │
│ Job Objects, ConPTY) · secrets (Credential Manager) · settings · jobs · i18n (Fluent)   │
├────────────────────────────────────────────────────────────────────────────────────────┤
│ platform (seul crate avec `unsafe`, API Windows)   core (erreurs, bus, chemins, ids)    │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

### 8.2 Modules et responsabilités

| Module | Crate | Responsabilité | Ne fait **pas** |
|---|---|---|---|
| **Core** | `nexora-core` | `AppError` à codes stables, identifiants (UUIDv7), bus d'événements, `pathguard`, horloge | Aucun accès à la base, au réseau ni aux processus |
| **Platform** | `nexora-platform` | API Windows : volumes, attributs, priorités, DWM, Shell, instance unique, Toolhelp32 | Aucune logique métier |
| **Process** | `nexora-process` | Exécution sans shell (arguments séparés, délai, sortie bornée), Job Objects, ConPTY | Ne passe jamais une chaîne à un shell |
| **Database** | `nexora-db` | Connexions SQLite, migrations, requêtes typées, sauvegardes | Aucune logique métier |
| **Secrets** | `nexora-secrets` | Credential Manager, type `Secret` masqué, masquage des logs | Ne journalise jamais une valeur |
| **Settings · Jobs · I18n** | `nexora-settings` · `nexora-jobs` · `nexora-i18n` | Registre typé des paramètres ; tâches de fond (priorités, pause, annulation) ; traductions Fluent et formats | — |
| **Discovery** | `nexora-discovery` | Parcours parallèle de tout l'ordinateur, exclusions, dépôts et marqueurs, surveillance | N'écrit jamais sur le disque analysé |
| **Project Manager** | `nexora-projects` | Catalogue, métadonnées, tags, éditeurs | N'exécute pas Git |
| **Git Manager** | `nexora-git` | Git en ligne de commande, parsers, file de statuts | Aucun appel à l'API GitHub |
| **GitHub Integration** | `nexora-github` | Device Flow, client REST, cache ETag, limites | N'exécute aucune commande Git |
| **Terminal Manager** | `nexora-terminal` | Shells, sessions, tampon, profils, commandes, consentement | Ne lance aucune commande sans accord |
| **Interface (intégration)** | `nexora-ui` | Couche fine sur GPUI : thème, textes traduits (`Msg`), registre des raccourcis, état de la fenêtre, outils de test | Aucune logique métier |
| **Design system** | `nexora-widgets` | Composants écrits dans le projet sur GPUI (boutons, champs, menus, dialogues, listes, onglets, code, Markdown) | — |
| **Application** | `nexora-app` | Binaire `nexora.exe`, services, vues, routeur, palette | — |
| **Monitoring** | `nexora-monitoring` | Statistiques locales, temps par projet, processeur et mémoire de l'application, serveurs locaux | N'envoie rien ; hors de NEXORA, ne lit que les ports écoutés, page ouverte |
| **Plugins** | `nexora-plugins` | Manifests, permissions, registre, fichiers signés et exécution isolée des extensions | Ne donne rien au code tiers : `nexora-app` répond à ses demandes |

### 8.3 Règles de dépendances

- Les crates forment un **graphe acyclique** (Cargo refuse les cycles). Les **couches** sont en plus vérifiées par `cargo xtask check-layers` en CI.
- Couches : `core` → infrastructure (`platform`, `process`, `db`, `secrets`, `settings`, `jobs`, `i18n`) → domaines → `nexora-app`. `nexora-ui` et `nexora-widgets` ne dépendent d'aucun domaine.
- Un domaine ne dépend d'un autre que pour ses types et dans le sens autorisé ; toute orchestration entre domaines vit dans `nexora-app::services`.
- Les réactions croisées passent par le **bus d'événements**.
- `unsafe` est refusé (`unsafe_code = "deny"`) dans tout l'espace de travail ; seul `nexora-platform` le lève, ce que vérifie `cargo xtask check-layers`. Chaque bloc y est justifié et testé.

### 8.4 Communication

| Canal | Usage | Technologie |
|---|---|---|
| Appels de fonctions | Vues → services | Appels Rust directs, exécutés sur le pool de travail ; jamais sur le thread de l'interface |
| Événements de domaine | Domaines → services → vues | Bus interne (`crossbeam-channel`) ; l'interface est réveillée par `EventLoopProxy` |
| Flux haut débit | Sortie des terminaux, progression du scan | Canaux bornés avec contrôle de flux ; regroupement par image affichée |
| Invalidation | Rafraîchissement de l'interface | Un événement invalide les ressources réactives concernées ; seules les zones modifiées sont redessinées |

### 8.5 Répartition domaines / interface

| Domaines et services | Interface |
|---|---|
| Système de fichiers, scan, processus, PTY, réseau, base, coffre | Rendu, interactions, navigation, état visuel, disposition |
| Validation de toutes les entrées (chemins, identifiants, arguments Git) | Validation de formulaires pour l'ergonomie seulement |
| Détient les tokens ; aucune vue n'en voit la valeur | Ne manipule aucun secret |
| Cache, index, planification des tâches de fond | Signaux réactifs et caches d'affichage bornés |

### 8.6 Dépendances spécifiques aux plateformes

| Sujet | Windows (cible V1) | Linux (futur) | macOS (futur) |
|---|---|---|---|
| Rendu | GPUI sur Direct3D 11 | GPUI (Vulkan) | GPUI (Metal) |
| Fenêtres | GPUI, barre de titre native, Mica (Windows 11) | GPUI (Wayland, X11) | GPUI |
| Accessibilité | UI Automation (AccessKit) | AT-SPI (AccessKit) | NSAccessibility (AccessKit) |
| PTY | ConPTY (Windows 10 1809+) | Unix PTY | Unix PTY |
| Coffre de secrets | Credential Manager | Secret Service | Keychain |
| Scan complet | Disques fixes, attributs OneDrive, priorité E/S basse, MFT/USN en option future | `/` hors `/proc`, `/sys`, `/dev`, `/run`, `/snap`, montages réseau | `/` et `/Volumes`, « Accès complet au disque » |
| Shells | pwsh, powershell, cmd, Git Bash, WSL | `$SHELL`, `/etc/shells` | `$SHELL`, `/etc/shells` |
| Processus | `CREATE_NO_WINDOW`, Job Objects | Groupes de processus, signaux | Groupes de processus, signaux |
| Installateur | NSIS, signature Authenticode | AppImage, `.deb`, `.rpm` | `.dmg`, notarisation |

## 9. Stack technique

| Domaine | Choix | Justification |
|---|---|---|
| Langage | **Rust** stable, édition 2024 (`rust-toolchain.toml`) | Performance native, mémoire maîtrisée sans ramasse-miettes, sûreté mémoire, un seul langage |
| Interface | **GPUI** (`gpui`, `gpui_platform`), Apache-2.0 | Framework de l'éditeur Zed : rendu par la carte graphique (Direct3D 11), mise en page flexbox, texte (DirectWrite), IME, focus, actions et raccourcis, listes virtualisées, animations, accessibilité AccessKit, tests sans fenêtre ([ADR-0012](./docs/adr/0012-interface-gpui.md)) |
| Composants | **`nexora-widgets`**, écrits dans le projet | Aspect et comportement propres à NEXORA, sans bibliothèque de composants tierce |
| Intégration | **`nexora-ui`** (couche fine) | Thème, textes traduits, raccourcis, état de la fenêtre : les vues ne dépendent pas partout des détails de GPUI |
| API système | **`windows`** | ConPTY, Job Objects, Credential Manager, DWM, Shell, volumes |
| Concurrence | Threads standard, pool borné, `crossbeam-channel` | Aucun runtime async : moins de mémoire, comportement prévisible |
| Base de données | **SQLite** via `rusqlite` (SQLite intégré, FTS5) | Un fichier local, rapide, éprouvé |
| Migrations | Exécuteur maison, fichiers SQL numérotés | Base existante reprise sans conversion |
| Sérialisation | `serde`, `serde_json` | Standard |
| Erreurs | `thiserror`, codes stables | Erreurs typées traduites par l'interface |
| Logs | `tracing` + rotation + masquage | Logs structurés sans secrets |
| Git | **Git en ligne de commande** uniquement ([ADR-0007](./docs/adr/0007-git-cli-uniquement.md)) | Compatibilité totale (hooks, identifiants, configuration) |
| HTTP | `ureq` + `native-tls` (SChannel) | Léger, certificats du système |
| Terminal | `alacritty_terminal` + ConPTY maison | Émulateur éprouvé, rendu par GPUI (modèle du terminal de Zed) |
| Recherche floue | `nucleo-matcher` | Très rapide (moteur de Helix) |
| Coloration | `tree-sitter`, `syntect` | Éditeur ; blocs de code et langages sans grammaire |
| Markdown | `pulldown-cmark` | Rendu sûr, sans HTML brut |
| Diff | Sortie de Git + `imara-diff` (intra-ligne) | Rapide |
| Traductions | **Fluent** (`fluent-bundle`) + type `Msg` | Anglais et français ; un texte en dur ne compile pas |
| Surveillance | `notify` | Mises à jour incrémentales |
| Icônes et polices | Lucide (SVG), Inter, JetBrains Mono | Embarquées |
| Tests | `cargo test`, `insta`, `proptest`, `cargo-llvm-cov` | Captures de rendu, propriétés, fuzzing sur corpus, couverture |
| Qualité | `rustfmt`, `clippy`, `cargo-deny`, `cargo-machete` | Bloquant en CI |
| Build | `cargo xtask`, NSIS | Aucun Node, pnpm ni Task |
| Mises à jour | `ed25519-dalek` | Manifeste signé |

## 10. Structure des dossiers

> Vue d'ensemble. Le détail est dans [Documentation.md](./Documentation.md#2-structure-du-dépôt).

```
NEXORA/
├── README.md  CHANGELOG.md  CONTRIBUTING.md  SECURITY.md  LICENSE  Documentation.md
├── Cargo.toml  Cargo.lock         # Espace de travail Cargo
├── rust-toolchain.toml            # Version de Rust figée
├── deny.toml                      # Licences, failles, doublons (cargo-deny)
├── rustfmt.toml  clippy.toml  .editorconfig
├── .github/                       # workflows (ci, release, audit), modèles d'issues et de PR
├── crates/
│   ├── nexora-core/               # Erreurs, bus, pathguard, identifiants
│   ├── nexora-platform/           # API Windows (seul crate avec unsafe)
│   ├── nexora-process/            # Exécution sans shell, Job Objects, ConPTY
│   ├── nexora-secrets/  nexora-settings/  nexora-jobs/
│   ├── nexora-db/
│   │   ├── migrations/            # 00001_init.sql… (jamais modifiées une fois publiées)
│   │   └── src/queries/           # Requêtes typées
│   ├── nexora-i18n/
│   │   └── locales/en|fr/         # Catalogues Fluent (.ftl)
│   ├── nexora-discovery/  nexora-projects/  nexora-git/  nexora-github/  nexora-terminal/
│   ├── nexora-tasks/  nexora-notes/  nexora-snippets/  nexora-environments/  nexora-files/
│   ├── nexora-editor/  nexora-syntax/  nexora-lsp/  nexora-search/  nexora-workspaces/
│   ├── nexora-monitoring/  nexora-plugins/  nexora-updates/  nexora-ai/  nexora-registry/
│   ├── nexora-e2e/                # Tests de bout en bout
│   ├── nexora-ui/                 # Intégration de GPUI : thème, textes traduits, raccourcis, tests
│   ├── nexora-widgets/            # Composants écrits sur GPUI
│   └── nexora-app/                # Binaire nexora.exe : services, vues, routeur
│       ├── assets/                # Polices, icônes, logos
│       └── src/views/             # dashboard, projects, git, github, terminals, settings…
├── xtask/                         # Tâches de développement (build, lint, i18n, licences, package)
├── build/                         # Icône, manifeste Windows, script NSIS
└── docs/                          # ARCHITECTURE, SECURITY, PERFORMANCE, TESTING, adr/…
```

Chaque crate contient ses tests unitaires (`#[cfg(test)]`) ; les tests d'intégration sont dans `tests/`.

## 11. Prérequis

**Windows 10 (1809+) / Windows 11**

| Outil | Version | Rôle |
|---|---|---|
| Rust (`rustup`) | Version de `rust-toolchain.toml`, cible `x86_64-pc-windows-msvc` | Compilation |
| Visual Studio Build Tools | 2022 ou plus (C++ et SDK Windows) | Éditeur de liens MSVC |
| Git | ≥ 2.40 | Développement ; l'application se contente de 2.30, sauf pour réécrire l'historique (2.40) |
| NSIS | ≥ 3 (optionnel) | Installateur |

Aucun Node.js ni pnpm n'est nécessaire.

**Linux (futur)** : `libxkbcommon`, `libwayland`, pilotes Vulkan. **macOS (futur)** : Xcode Command Line Tools.

**À l'exécution**, l'application n'a besoin que de **Git**.

## 12. Installation de l'environnement de développement

```powershell
# 1. Cloner
git clone <url-du-depot> NEXORA
cd NEXORA

# 2. Rust (la version est lue dans rust-toolchain.toml)
winget install Rustlang.Rustup

# 3. Vérifier l'environnement
cargo xtask doctor        # vérifie Rust, MSVC, Git, NSIS
```

## 13. Lancement en développement

```powershell
cargo xtask dev           # Application en mode développement, ressources rechargées à chaud
cargo xtask gallery       # Galerie des composants du design system
cargo run -p nexora-app   # Lancement direct
```

Variables de développement (fichier `.env`, jamais commité) :

| Variable | Défaut | Rôle |
|---|---|---|
| `NEXORA_LOG_LEVEL` | `debug` en développement | Niveau des logs |
| `NEXORA_DATA_DIR` | dossier de données de l'application | Isoler les données de développement |
| `NEXORA_GITHUB_CLIENT_ID` | Client ID de l'OAuth App de développement | Device Flow (le Client ID n'est pas un secret) |
| `NEXORA_DISABLE_UPDATER` | `1` en développement | Désactive la vérification des mises à jour |
| `NEXORA_DISCOVERY_ROOTS` | vide | En développement, limite le scan à des dossiers donnés |

## 14. Compilation

```powershell
cargo xtask build          # Binaire release : target/release/nexora.exe
cargo xtask package        # Binaire + installateur NSIS
cargo xtask licenses       # Régénère THIRD_PARTY_NOTICES.md
```

Le Client ID GitHub public et la version sont injectés à la compilation (variables d'environnement lues par `option_env!`). Les versions sont préparées par `cargo xtask publish`, avec un manifeste de mise à jour signé (ed25519) et l'inventaire des composants. La signature Authenticode est prête mais attend un certificat ([docs/UPDATES.md](./docs/UPDATES.md)).

## 15. Configuration

| Élément | Emplacement (Windows) | Contenu |
|---|---|---|
| Base de données | `%APPDATA%\NEXORA\data\nexora.db` | Projets, tâches, notes, paramètres… |
| Sauvegardes | `%APPDATA%\NEXORA\backups\` | Copies automatiques de la base |
| Logs | `%LOCALAPPDATA%\NEXORA\logs\` | Logs rotatifs, sans secrets |
| Cache | `%LOCALAPPDATA%\NEXORA\cache\` | Cache des images et de la coloration, points de reprise du scan |
| Secrets | Windows Credential Manager (`NEXORA/*`) | Tokens GitHub, variables secrètes |

- Les **paramètres utilisateur** sont stockés en base (table `settings`) et exportables en JSON, sans secrets.
- Les paramètres sont **déclarés par chaque module** dans un registre typé (clé, type, défaut, validation, catégorie). L'écran de paramètres est généré à partir de ce registre.
- Paramètres de découverte principaux : mode (`full_computer` par défaut, `selected_roots`), disques inclus et exclus, inclusion des disques amovibles, des lecteurs réseau et de WSL, exclusions, détection des projets sans Git, dépôts imbriqués, fréquence du re-scan complet, priorité du scan.
- La version **portable** (`cargo xtask package --portable`) garde ses données à côté de l'exécutable, dans `nexora-data`.

## 16. Base de données

- **Moteur** : SQLite (`rusqlite`, SQLite intégré au binaire), mode WAL, `foreign_keys = ON`, `busy_timeout` configuré.
- **Migrations** : fichiers SQL numérotés (`crates/nexora-db/migrations/00001_init.sql`), embarqués dans le binaire, appliqués automatiquement au démarrage, chacun dans une transaction, **précédés d'une sauvegarde automatique** (`VACUUM INTO`). Les sections `-- +migrate Down` existent pour le développement ; en production, la restauration se fait depuis la sauvegarde.
- **Requêtes** : écrites en SQL, appelées par des fonctions Rust typées ; un test prépare chaque requête sur une base migrée.
- **Identifiants** : UUIDv7 (`TEXT`), triables chronologiquement, compatibles avec une future synchronisation.
- **Dates** : entiers (millisecondes UTC). Les booléens sont des `INTEGER` contraints (`CHECK (x IN (0,1))`).
- **Sauvegardes** : avant chaque migration, quotidiennement en rotation (7 par défaut), manuellement depuis *Settings › Storage*. Export et import disponibles.
- **Règles de suppression** : retirer un projet de l'application **ne supprime jamais de fichiers sur le disque**. Les données liées (dépôt Git en cache, profils de terminal) sont supprimées en cascade, tandis que les tâches et les notes sont **détachées** (projet mis à `NULL`), sauf si l'utilisateur choisit autre chose. Un projet retiré est mémorisé comme « ignoré » pour ne pas être réimporté au scan suivant.
- **Aucun secret** en base : les tables ne contiennent que des **références** vers le coffre système.

Tables principales : `projects`, `discovery_volumes`, `discovery_roots`, `discovery_exclusions`, `discovery_runs`, `discovery_checkpoints`, `ignored_paths`, `project_technologies`, `workspaces`, `workspace_projects`, `git_repositories`, `git_remotes`, `terminal_profiles`, `terminal_sessions`, `saved_commands`, `tasks`, `task_events`, `notes`, `note_folders`, `note_revisions`, `note_links`, `entity_links`, `snippets`, `snippet_categories`, `tags` (avec des tables de liaison par entité), `notifications`, `settings`, `github_accounts`, `github_repository_cache`, `github_api_cache`, `recent_activity`, `plugin_configurations`, `environment_tools`, `project_env_profiles`, `project_env_vars`, `file_favorites`, `search_history`, `usage_sessions`, et l'index FTS5 `search_index`.

Le schéma détaillé (colonnes, contraintes, index, cascades) figure en **annexe B** de [ROADMAP.md](./ROADMAP.md#annexe-b--schéma-sqlite-de-référence) ; voir aussi `docs/DATABASE.md`.

## 17. Configuration GitHub

> Implémenté (Phase 06, MVP) : voir [docs/GITHUB_INTEGRATION.md](./docs/GITHUB_INTEGRATION.md).

**Méthode unique : OAuth Device Flow**

1. L'utilisateur clique sur *Se connecter à GitHub*.
2. L'application obtient un code utilisateur et ouvre `https://github.com/login/device` dans le navigateur système.
3. L'utilisateur saisit le code et autorise l'application.
4. L'application reçoit le token, le stocke dans le **coffre système** et n'en conserve en base qu'une référence.

Cette méthode ne nécessite **aucun secret client** embarqué dans l'application, ce qui la rend adaptée aux applications desktop distribuées.

**Autorisations demandées** (OAuth App) : `repo` (lecture des dépôts privés, PR, issues), `read:org` (dépôts d'organisation), et `workflow` uniquement si l'utilisateur active des actions sur les workflows. Le choix d'une *OAuth App* plutôt qu'une *GitHub App* est expliqué dans l'[ADR-0009](./docs/adr/0009-authentification-github.md) ; `user:email` est aussi demandé (attribution des commits), et les autres scopes ne le sont qu'au besoin.

**Pour les contributeurs** : créer une OAuth App de développement sur GitHub (*Settings › Developer settings › OAuth Apps*), activer *Device Flow*, puis renseigner `NEXORA_GITHUB_CLIENT_ID`.

**Important** : la **détection** des dépôts GitHub sur l'ordinateur ne nécessite **aucune connexion**, car elle repose sur les remotes locaux. La connexion sert à enrichir les informations (visibilité, PR, issues, Actions, état distant). Les opérations `push`/`pull`/`fetch` passent par Git et utilisent **les identifiants Git de l'utilisateur** (Git Credential Manager, clés SSH). Le token GitHub de l'application sert uniquement à l'API REST.

## 18. Sécurité

> Résumé ; le détail, les mesures en place et les risques acceptés sont dans [docs/SECURITY.md](./docs/SECURITY.md). Aucun audit externe n'a encore eu lieu.

- **Secrets** : tokens dans le coffre système ; jamais en base, jamais dans l'interface, jamais dans les logs. Une couche de masquage des logs reconnaît les motifs de tokens GitHub (`gh[pousr]_…`, `github_pat_…`) et les URL contenant des identifiants.
- **Aucune WebView, aucun IPC** : l'interface et les domaines sont dans le même processus Rust ; il n'existe aucune surface JavaScript ni aucun port local à protéger. Les services valident néanmoins toutes leurs entrées. `unsafe` est confiné à `nexora-platform`.
- **Scan de l'ordinateur** : strictement en lecture, aucune donnée transmise, chemins découverts stockés uniquement en local, exclusions modifiables, option « Dossiers choisis » pour les utilisateurs qui ne veulent pas de scan complet.
- **Validation des chemins** : nettoyage, résolution des liens, vérification d'appartenance à un projet connu, refus des traversées (`..`) et des échappements par lien symbolique, gestion des préfixes Windows.
- **Exécution de processus** : uniquement par `nexora-process`, avec des arguments toujours séparés, jamais de chaîne passée à un shell ; séparateur `--` avant les chemins ; refus des références commençant par `-` ; `GIT_TERMINAL_PROMPT=0` ; timeouts.
- **Aucune exécution automatique** : commandes favorites et commandes de démarrage confirmées explicitement ; une modification redemande confirmation.
- **Opérations destructrices** : confirmation avec description des conséquences.
- **Contenu affiché** : Markdown rendu sans HTML brut, liens externes ouverts dans le navigateur système selon une liste blanche de schémas.
- **Extensions** : permissions explicites refusées par défaut, isolation.
- **Erreurs** : messages utilisateur sans données sensibles, détails techniques masqués dans les logs.
- **Mises à jour** : paquets signés (ed25519), signature vérifiée avant installation.
- **Dépendances** : `cargo deny` (licences, failles RustSec, doublons) et `cargo audit` en CI.

Pour signaler une faille : [SECURITY.md](./SECURITY.md).

## 19. Performance

Objectifs ; les mesures, y compris les objectifs manqués (taille du binaire), sont dans [docs/PERFORMANCE.md](./docs/PERFORMANCE.md) :

| Indicateur | Objectif |
|---|---|
| Démarrage à froid jusqu'à l'interface utilisable | < 1 s (indépendant du scan) |
| Premier scan complet d'un disque SSD de 500 Go (~1 M de dossiers) | < 5 min en priorité basse, interface fluide pendant tout le scan |
| Re-scan incrémental des dépôts connus (300 dépôts) | < 30 s |
| Liste de 500 projets : rendu et filtrage | < 100 ms par interaction |
| Rafraîchissement du statut Git d'un dépôt moyen | < 300 ms |
| Mémoire au repos (5 projets ouverts, 3 terminaux) | Ensemble de travail < 80 Mo, mémoire privée < 100 Mo |
| Processeur au repos | 0 % (rendu à la demande) |
| Première image affichée | < 400 ms |
| Latence de frappe dans un terminal | < 8 ms côté application |
| Défilement d'une liste de 10 000 projets | 120 images/s sur un écran 120 Hz |

Moyens : parcours parallèle à concurrence bornée et **élagage** des sous-arbres (exclusions, arrêt dans les dépôts trouvés), points de reprise, indexation incrémentale, cache, pagination, virtualisation des listes, chargement différé, traitements asynchrones, debouncing, surveillance de fichiers ciblée, file de priorité pour les statuts Git (projets visibles d'abord), requêtes GitHub conditionnelles (ETag), nettoyage périodique du cache.

## 20. Tests

> Résumé ; les tests en place sont décrits dans [Documentation.md](./Documentation.md#9-tests-et-qualité).

| Niveau | Outils | Portée |
|---|---|---|
| Unitaires | `cargo test`, tests en table, `proptest`, fuzzing (`proptest` sur des corpus versionnés), fichiers de référence | Parsers Git, URL de remotes, chemins, exclusions, technologies, récurrence |
| Intégration | Dossier `tests/` de chaque crate, dépôts Git temporaires, SQLite temporaire, serveur HTTP local pour GitHub, arborescences synthétiques | Git réel, migrations, client GitHub, PTY, scan |
| Concurrence | Tests de stress des canaux et du pool, Miri sur les parties concernées | Bus, tâches de fond, scan, terminaux |
| Sécurité | Tests dédiés, `cargo deny`, `cargo audit` | Traversées, injection d'arguments, masquage des secrets |
| Interface | Rendu sans écran (CPU) et captures `insta` ; requêtes sur l'arbre d'accessibilité (rôle, nom) ; injection d'événements clavier et souris | Composants, vues, états d'erreur et de chargement, navigation clavier |
| Bout en bout | Application réelle pilotée par l'arbre d'accessibilité | Parcours utilisateurs complets |
| Performance | `examples/perf.rs`, session d'endurance, mesures de mémoire et de latence | Scan, statut Git, recherche, rendu |
| Qualité | `clippy` (pedantic), `rustfmt`, `cargo xtask check-layers`, `cargo xtask i18n-check` | Bloquant en CI |
| Couverture | `cargo llvm-cov` via `cargo xtask coverage` | 80 % pour les domaines sensibles, 60 % ailleurs ; bloquant |

```powershell
cargo xtask test          # Tous les tests
cargo xtask lint          # rustfmt, clippy, couches, traductions, cargo-deny
cargo test --release --workspace fuzz_   # Fuzzing des parsers
cargo xtask coverage      # Couverture par crate (--screens : avec les parcours de bout en bout)
cargo xtask e2e           # Parcours dans l'application réelle (ouvre des fenêtres)
```

## 21. Roadmap

La roadmap complète (24 phases, identifiants de tâches, priorités, estimations, critères d'acceptation) est disponible dans **[ROADMAP.md](./ROADMAP.md)**. La réécriture en Rust (phases R00 à R13) est terminée.

| Jalon | Contenu principal |
|---|---|
| **Prototype** | Shell d'application, base SQLite, scan de tout l'ordinateur (version de base), liste des projets, terminal PowerShell, statut Git en lecture |
| **MVP** | Découverte complète, incrémentale et reprenable ; Project Manager ; Git quotidien ; terminaux multiples ; connexion GitHub et page GitHub globale ; dashboard de base |
| **Beta** | PR, issues, Actions, merge/rebase/conflits, tâches, notes, snippets, environnements, fichiers, recherche globale, workspaces, notifications |
| **Release Candidate** | Statistiques, extensions internes, paramètres complets, audit de sécurité, performance, tests, packaging, mises à jour |
| **V1.0** | Version stable, signée, documentée, utilisable au quotidien sous Windows |
| **Versions futures** | Extensions tierces, scan NTFS accéléré, Linux et macOS |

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

**Rust**
- `rustfmt` et `clippy` (pedantic, avertissements bloquants) obligatoires ; `cargo deny` en CI.
- `unsafe` interdit hors de `nexora-platform` ; chaque bloc y est justifié par un commentaire `// SAFETY:` et testé.
- Pas de `unwrap` ni de `expect` hors des tests et de l'initialisation ; erreurs typées (`thiserror`) converties en `AppError` à code stable à la frontière des services.
- Toute opération longue accepte un jeton d'annulation et s'exécute sur le pool de travail, jamais sur le thread de l'interface.
- Aucun thread sans propriétaire : chaque thread a un mécanisme d'arrêt.
- Toute exécution de processus passe par `nexora-process`, tout chemin venant de l'extérieur par `pathguard`, tout schéma par une migration.

**Interface**
- Composants accessibles : navigation clavier, rôle et nom exposés à l'accessibilité de GPUI (AccessKit), contraste AA.
- Aucun texte d'interface en dur : les composants n'acceptent que des `Msg` (clé de traduction), rédigées en anglais et traduites en français dans le même commit.
- Les domaines ne renvoient jamais de phrase destinée à l'utilisateur, seulement des codes et des paramètres traduits par l'interface.
- Aucune image redessinée sans changement : aucune animation ni minuterie ne tourne quand rien ne change ; tout cache a une taille maximale.

## 24. Gestion des versions

- **SemVer** : `MAJEUR.MINEUR.CORRECTIF`. Pré-versions : `-alpha.N` (Prototype/MVP), `-beta.N`, `-rc.N`.
- Tags Git `vX.Y.Z`. `CHANGELOG.md` généré depuis les commits conventionnels (git-cliff ou release-please, à décider).
- La **version du schéma de base** est indépendante de la version de l'application.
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

- NEXORA est une **pré-version** : elle a été essayée surtout sur un seul ordinateur, sous Windows 11. Windows 10, les processeurs ARM et les disques lents n'ont pas été vérifiés.
- L'installateur n'est **pas signé** : Windows SmartScreen avertit à l'installation.
- Les objectifs de performance sont des **cibles** ; les mesures sont à part.
- Les estimations de la roadmap sont **indicatives** et ne constituent pas des engagements de délai.
- Le **scan de tout l'ordinateur** lit la structure de tous les disques locaux (en lecture seule) ; il peut être limité à des dossiers choisis.
- Le support **Linux et macOS** est prévu dans l'architecture mais **pas garanti** avant une version ultérieure à la V1.0.
- Les **extensions tierces** s'installent depuis un fichier : il n'y a ni catalogue, ni revue. NEXORA ne vérifie pas qui est leur auteur.
- L'application **ne modifie jamais** les fichiers des projets découverts sans action explicite de l'utilisateur (opérations Git demandées).
- Les fonctionnalités GitHub dépendent de l'API GitHub, de ses limites et de ses conditions d'utilisation.

## 27. Risques identifiés

| Risque | Impact | Mitigation prévue |
|---|---|---|
| Durée et coût du scan de tous les disques (millions de dossiers, HDD, antivirus) | Lenteur, machine ralentie | Priorité CPU/E/S basse, élagage agressif, concurrence bornée, pause et reprise, points de reprise, scan NTFS accéléré en version future |
| Fichiers cloud (OneDrive), lecteurs réseau, `\\wsl$` | Téléchargements involontaires, blocages | Attributs « à la demande » détectés et ignorés, réseau et WSL exclus par défaut, timeouts par dossier |
| Perception d'intrusion du scan complet | Méfiance des utilisateurs | Lecture seule, données locales, mode « Dossiers choisis » |
| Particularités de ConPTY (redimensionnement, séquences, anciens Windows 10) | Terminaux instables | Prototype précoce, version minimale de Windows documentée |
| GPUI n'est pas en version 1.0 (changements d'API) | Travail de mise à niveau | Version figée, montées de version dédiées et testées, vues isolées derrière `nexora-ui` |
| Saisie de texte (IME, touches mortes) et accessibilité d'une interface native | Utilisateurs exclus | Testées dès le prototype ; accessibilité de GPUI ; parcours au Narrateur avant la bascule |
| Mémoire du pilote graphique | Objectif de mémoire au repos difficile à tenir | Mesurée dès le prototype ; objectif révisé avec les mesures si nécessaire |
| Prompts d'identifiants Git bloquants (HTTPS, passphrase SSH) | Opérations figées | `GIT_TERMINAL_PROMPT=0`, timeouts, annulation, délégation au Git Credential Manager |
| Rate limits GitHub avec des centaines de dépôts découverts | Données incomplètes | ETag, cache, priorisation, synchronisation manuelle, affichage du quota |
| Coût et réputation de la signature de code (SmartScreen) | Avertissements à l'installation | Signature prête dans l'installateur, certificat à obtenir |
| Dérive du périmètre | V1.0 jamais livrée | Jalons stricts, priorités P0 à P3, fonctionnalités avancées en versions futures |

---

<sub>NEXORA : nom provisoire.</sub>
