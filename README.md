<div align="center">

<img src="./crates/nexora-app/resources/appicon.svg" width="136" alt="Logo de NEXORA : un N en ruban plié, traversé par quatre lignes de couleur">

# NEXORA

**Tous vos projets de développement dans une seule application Windows.**

Git, GitHub, terminaux, éditeur, tâches et notes, réunis autour de chaque projet.

[![Windows 10 et 11](https://img.shields.io/badge/Windows-10_et_11-7472f0?style=flat-square&labelColor=0e0f11)](#installer)
[![Écrit en Rust](https://img.shields.io/badge/Rust-interface_native-7472f0?style=flat-square&labelColor=0e0f11)](#sous-le-capot)
[![Licence PolyForm Strict 1.0.0](https://img.shields.io/badge/licence-PolyForm_Strict-7472f0?style=flat-square&labelColor=0e0f11)](#licence)

**[Télécharger](https://nexora.abdelrahimriche.com)** · [Guide](./docs/user/fr/README.md) · [English guide](./docs/user/en/README.md) · [Nouveautés](./CHANGELOG.md) · [Signaler un bug](https://github.com/AbdelRMB/NEXORA/issues/new/choose)

<br>

<img src="./docs/screenshots/git-fr.png" alt="La page Git d'un projet : les fichiers modifiés, le diff et le commit">

</div>

## Pourquoi NEXORA

Un projet, c'est un dépôt Git, une page GitHub, deux ou trois terminaux, un éditeur, une liste de tâches et des notes. D'habitude, chacun vit dans sa fenêtre et aucun ne connaît les autres.

NEXORA les réunit. Il retrouve les dépôts déjà présents sur vos disques, puis donne à chaque projet son espace : vous l'ouvrez, tout est là. Vous passez à un autre, les terminaux du premier continuent de tourner.

Il répond à trois questions :

- **Où en sont mes projets ?** Les modifications oubliées, les commits jamais poussés, les branches en retard.
- **Qu'est-ce que je dois faire ?** Les tâches du jour, les pull requests à relire.
- **Où est-ce que je m'étais arrêté ?** Les projets, les terminaux et la disposition reviennent comme avant.

NEXORA ne remplace pas votre IDE. Son éditeur suffit pour une retouche ; pour le reste, il ouvre le vôtre au bon endroit.

## Ce qu'il sait faire

### Retrouver tous vos projets

NEXORA parcourt vos disques en lecture seule et dresse la liste de vos dépôts : langage, branche, état Git, lien GitHub. Vous pouvez limiter la recherche à certains dossiers.

![La liste des projets](./docs/screenshots/projects-fr.png)

### Travailler avec Git et GitHub

- **Git** : diff coloré, commit, push et pull, branches, stashes, historique en graphe, résolution des conflits. Merge, rebase et reset montrent ce qu'ils vont changer avant d'agir.
- **GitHub** : pull requests et relecture, issues, Actions avec leurs journaux, releases, administration d'un dépôt.

### Garder ses terminaux à portée de main

PowerShell, invite de commandes, Git Bash et WSL, en onglets ou côte à côte, ouverts dans le bon dossier. Les commandes enregistrées se lancent en un clic, après votre accord.

![Un terminal dans un projet](./docs/screenshots/terminals-fr.png)

### Modifier un fichier sans changer de fenêtre

Coloration, curseurs multiples, deux volets et marge Git. Avec un serveur de langage installé, vous avez aussi la complétion, les erreurs et le renommage.

![L'éditeur](./docs/screenshots/files-fr.png)

### Suivre son travail

Les tâches s'affichent en liste, en Kanban ou en calendrier. Les notes s'écrivent en Markdown. Les unes et les autres se relient à un projet ou à un commit.

![Les tâches](./docs/screenshots/tasks-fr.png)

### Et aussi

| | |
|---|---|
| **Palette `Ctrl+K`** | Projets, fichiers, commandes, tâches, notes et commits, depuis le clavier |
| **Espaces de travail** | Un ensemble de projets et de terminaux par contexte : travail, perso, client |
| **Snippets** | Vos morceaux de code, avec variables |
| **Environnements** | Les versions de Node, Python, Rust, Go ou Java installées, et celles que le projet attend |
| **Modules au choix** | Docker, Kubernetes, bases de données, GitLab et Bitbucket |
| **Requêtes HTTP** | Un client API par projet, avec import OpenAPI |
| **Extensions** | Un catalogue signé, ou [la vôtre](https://nexora.abdelrahimriche.com/developers/) |
| **Synchronisation** | Entre vos ordinateurs ou en équipe, par un dossier chiffré |
| **Apparence** | Thème sombre ou clair, couleur d'accent, français et anglais |

## Vos données restent chez vous

- **Aucune télémétrie**, et aucun compte à créer. La connexion à GitHub est facultative.
- **Tout est local** : une base SQLite sur votre ordinateur, sauvegardée chaque jour.
- **Vos connexions sont dans le coffre de Windows**, jamais dans la base ni dans les journaux.
- **Rien ne s'exécute dans votre dos** : une commande enregistrée ou une extension demande d'abord votre accord.
- **Les mises à jour sont signées** : une mise à jour modifiée est refusée.

Le détail est dans la page [Confidentialité](./docs/user/fr/privacy.md) du guide.

## Installer

1. Téléchargez NEXORA sur **[nexora.abdelrahimriche.com](https://nexora.abdelrahimriche.com)**.
2. Installez [Git pour Windows](https://git-scm.com/download/win) si vous ne l'avez pas.
3. Ouvrez NEXORA : la recherche de vos projets commence toute seule.

Il faut Windows 10 (version 1809 ou plus récente) ou Windows 11, en 64 bits.

> [!NOTE]
> NEXORA est une **pré-version**, essayée surtout sous Windows 11. L'installateur n'est pas encore signé : Windows peut afficher un avertissement. Une version pour le Microsoft Store est en préparation ; Linux et macOS viendront plus tard.

## Sous le capot

NEXORA est écrit en **Rust**. Son interface est dessinée par la carte graphique avec [GPUI](https://www.gpui.rs), sans navigateur embarqué.

| Partie | Technologie |
|---|---|
| Interface | GPUI |
| Données | SQLite |
| Git | Le Git installé sur votre ordinateur |
| Terminaux | ConPTY et `alacritty_terminal` |
| Coloration du code | `tree-sitter` |
| Extensions | WebAssembly, isolées, avec permissions |
| Traductions | Fluent |

Chaque domaine a son crate dans [`crates/`](./crates). L'architecture et toutes les commandes sont décrites dans [Documentation.md](./Documentation.md).

### Compiler

Il faut [Rust](https://rustup.rs), les Build Tools de Visual Studio (C++ et SDK Windows) et Git 2.40 ou plus récent.

```powershell
git clone https://github.com/AbdelRMB/NEXORA.git
cd NEXORA
cargo xtask doctor    # vérifie les outils
cargo xtask dev       # lance la version de développement
cargo xtask build     # crée target/release/nexora.exe
```

Avant de proposer une modification : `cargo xtask lint` et `cargo xtask test`.

## Participer

- **Un bug ou une idée ?** [Ouvrez une issue](https://github.com/AbdelRMB/NEXORA/issues/new/choose).
- **Une modification ?** Lisez d'abord [CONTRIBUTING.md](./CONTRIBUTING.md).
- **Une faille de sécurité ?** [Signalez-la en privé](./SECURITY.md).

## Licence

NEXORA est gratuit pour un usage **non commercial**, sous licence [PolyForm Strict 1.0.0](./LICENSE). Vous pouvez lire le code et proposer des pull requests, mais pas redistribuer le logiciel ni en publier une version modifiée. Ce n'est donc pas une licence open source au sens de l'OSI.

Les composants tiers et leurs licences sont dans [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md).
