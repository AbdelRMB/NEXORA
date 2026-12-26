# Tests

Conventions et outils de test du projet. Les commandes sont dans [DEVELOPMENT.md](./DEVELOPMENT.md#2-commandes).

## 1. Niveaux

| Niveau | Où | Lancement | Contenu |
|---|---|---|---|
| Unitaire | Module `tests` (ou fichier `tests.rs`) à côté du code | `cargo xtask test` | Logique pure, parseurs, règles, domaines avec leurs dépendances simulées |
| Windows | Tests des crates `nexora-platform` et `nexora-process` | `cargo xtask test` sous Windows | ConPTY, Job Objects, registre, attributs de fichiers, jonctions |
| Avec un programme réel | Tests qui lancent `git`, `cmd.exe`… dans un dossier temporaire | `cargo xtask test` | Ignorés si le programme n'est pas installé ; jamais la configuration de l'utilisateur (`nexora-git`, module `testgit`) |
| Compatibilité | `crates/nexora-db/tests/old_database.rs` | `cargo xtask test` | Une base d'une ancienne version (`tests/fixtures/v11.db`) s'ouvre, se lit et se modifie ; seules les migrations ajoutées depuis s'y appliquent |
| Interface | Tests de `nexora-app`, `nexora-ui`, `nexora-widgets` | `cargo xtask test` | `TestAppContext` de GPUI, sans fenêtre visible : frappes et clics simulés, éléments trouvés par rôle et nom d'accessibilité |
| De bout en bout | `crates/nexora-e2e/tests/scenarios.rs` | `cargo xtask e2e` (ouvre des fenêtres ; ignorés par `cargo xtask test`) | La vraie application, compilée en développement, sur des données temporaires et un faux GitHub : cinquante et un parcours, joués en anglais, en français et en pseudo-langue, et un contrôle des clés brutes et des libellés coupés |
| Longue session | `crates/nexora-e2e/tests/endurance.rs` | `cargo test -p nexora-e2e --test endurance -- --ignored --nocapture` | Le même travail en boucle ; la mémoire, les threads et les handles ne doivent pas croître (`NEXORA_ENDURANCE_MINUTES`) |
| Installateur | `xtask/src/installer.rs` | `cargo xtask installer-test` | Un produit d’essai installé, mis à jour et retiré à côté de NEXORA, avec l’installateur puis avec un paquet MSI (`--msi` : lui seul) ; fichiers, raccourcis, registre et données vérifiés |
| Fuzzing | Tests `fuzz_*` (`proptest`) | `cargo test --release --workspace fuzz_` | Chaque parseur d'entrée externe reçoit des exemples de son corpus (`crates/<crate>/fuzz/corpus/<cible>/`) mutés octet par octet, et des octets quelconques : sorties et fichiers de Git, chemins, `.env`, `package.json`, manifeste de mise à jour, `layout.json`, `dashboard.json`, sortie du terminal, Markdown, adresses GitHub, lignes de commande ; quelques centaines de cas dans `cargo xtask test`, 200 000 chaque nuit en CI (`fuzz.yml`) |
| Couverture | `cargo xtask coverage [--strict] [--screens]` | Manuel, CI (`--strict`) | Lignes couvertes par crate : 80 % pour `core`, `discovery`, `git`, `github`, `process`, `secrets`, `db`, 60 % ailleurs ; `nexora-app` et `nexora-e2e` ne sont tenus à leur seuil qu’avec `--screens`, qui ouvre des fenêtres |

## 2. Règles d'écriture

- **Nommage** : une phrase en anglais qui décrit le comportement (`a_go_session_saved_without_its_screen_reads`).
- **Aucune dépendance au poste** : dossiers temporaires (`tempfile`, dans `%TEMP%/nexora-tests`, vidé par `cargo xtask test` avant et après), horloge `FakeClock` quand une date compte, dossier de données par `NEXORA_DATA_DIR` dans les essais manuels.
- **Processus** : un test ne lance un programme que par `nexora-process`, jamais par `std::process::Command`, sauf les tests de `nexora-process` lui-même et `nexora-e2e`, qui lance l’application comme le ferait Windows.
- **Données personnelles** : aucun chemin réel, nom d'utilisateur ou identifiant dans les tests et les fixtures ; un faux jeton se construit à l'exécution.
- **Interface** : chercher un élément par son rôle et son nom accessible, comme un lecteur d'écran ; textes attendus en anglais, sauf dans les tests de bout en bout, qui passent par les clés (`msg!`) pour valoir dans chaque langue.
- **Une correction de bogue** s'accompagne d'un test qui échoue sans elle. Une entrée qui a cassé un parseur rejoint son corpus de fuzzing ; les cas gardés par `proptest` dans `proptest-regressions/` se versionnent.

## 3. Outils

| Outil | Rôle |
|---|---|
| `nexora_ui::testing` (fonctionnalité `test-support`) | Arbre d'accessibilité capturé (`Tree::capture`, `find`, `names`), `click` par rôle et nom, `keys`, `press`, `bounds` |
| `nexora-github`, module `fake` | Faux GitHub local : compte, dépôts, organisations, `ETag` et `304`, pagination `Link`, quota, pannes par chemin (`fail`), réponses du Device Flow |
| `nexora-e2e` | `World` (dossiers, dépôts et faux GitHub d’un scénario) et `App` (la fenêtre : `click`, `fill`, `press`, `see`, `gone`, `text_problems`, et `shot`, qui écrit une image de la fenêtre dans le dossier `NEXORA_E2E_SHOTS`) ; les variables `NEXORA_E2E*` ne sont lues que par les builds de développement et ne laissent joindre que cet ordinateur |
| `cargo xtask visual` | Régression visuelle : les 12 écrans principaux, thèmes sombre et clair, comparés aux images acceptées avant (`--accept`). Les images restent dans `target/visual` : elles dépendent de l’écran, des polices et de la carte graphique, donc elles ne sont pas versionnées. Accepter avant une modification, comparer après ; `changes/` montre en rouge ce qui a bougé |
| `nexora_platform::automation` (fonctionnalité `automation`) | Lecture de l’écran par UI Automation, clics et touches envoyés à une seule fenêtre ; pas de combinaison de touches |
| `nexora_core::fuzz` (fonctionnalité `fuzz`) | Corpus d'une cible (`crate_corpus`) et entrées mutées (`inputs`, `text_inputs`) |
| `nexora-git`, module `testgit` | Dépôts réels dans des dossiers temporaires, avec une configuration isolée (`env()`) |
| `nexora-platform`, jonctions | Création de jonctions sans privilège, pour les tests de liens et de boucles de la découverte |
| `nexora-db`, `tests/fixtures/v11.db` | Base d'une ancienne version (schéma 11) |
| `nexora-widgets`, exemple `list_bench` | Défilement d'une liste de 10 000 lignes ([PERFORMANCE.md](./PERFORMANCE.md)) |

## 4. Couverture

Relevé du 2026-12-25 (`cargo xtask coverage --screens`, lignes) : tous les crates atteignent leur seuil. À 80 % : `nexora-core` 95,3 %, `nexora-db` 92,7 %, `nexora-discovery` 87,5 %, `nexora-git` 95,6 %, `nexora-github` 91,6 %, `nexora-process` 88,4 %, `nexora-secrets` 91,9 %. À 60 %, les plus bas : `nexora-app` 68,1 % (48,8 % sans les parcours de bout en bout), `nexora-platform` 79,5 %, `nexora-widgets` 80,9 %, `nexora-jobs` 86,9 %.

## 5. Vérifications manuelles

Les parcours qu'un test sans fenêtre ne couvre pas (rendu réel, Narrateur, ConPTY dans l'application, installateur) sont vérifiés sur la vraie application, avec un dossier de données séparé (`NEXORA_DATA_DIR`) : parcours à Tab et lecture par UI Automation de chaque vue, mesures de [PERFORMANCE.md](./PERFORMANCE.md).

### Compatibilité essayée

Le 2026-12-25, sur Windows 11 (build 26300, x64, compte en français) :

| Outil | Résultat |
|---|---|
| Git 2.30.0 | Tests de `nexora-git` et `nexora-app` réussis, sauf deux : réécrire l'historique demande Git 2.40, et l'application le dit (`GIT_VERSION_UNSUPPORTED`) |
| Git 2.52.0 et 2.56.1 | Tous les tests réussis |
| PowerShell 5.1 et 7.7, Git Bash, `cmd` | Utilisés par les tests des terminaux et les parcours |
| WSL | **Non essayé** avec une vraie distribution : seulement avec une fausse |
| Windows Defender | Protection en temps réel active pendant toutes les mesures ; analyse à la demande de `nexora.exe` : aucune menace |

Restent à essayer sur d'autres ordinateurs : Windows 10, Windows 11 23H2 et 24H2, ARM64, plusieurs écrans, profil sur un autre disque, installation sur une machine vierge.

La campagne à dérouler avant une version est dans [testing/REGRESSION.md](./testing/REGRESSION.md).

## 6. Bêta-test

1. **Canal** : le testeur choisit « Beta » dans *Settings › Updates* ; il reçoit alors les préversions publiées avec `cargo xtask publish --channel beta` ([UPDATES.md](./UPDATES.md)). Revenir à « Stable » attend la version stable suivante.
2. **Signalement** : le modèle « Bug » du dépôt demande la version, le canal, Windows et les étapes.
3. **Diagnostic, volontaire** : *Settings › Advanced › Diagnostic file* écrit un fichier texte sur l'ordinateur, secrets masqués. Rien n'est envoyé par l'application : le testeur le relit et choisit de le joindre.
