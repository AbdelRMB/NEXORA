# Projets

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md), interface avec GPUI : [ADR-0012](./adr/0012-interface-gpui.md)) : ce document décrit la version actuelle (Go, Wails, React). La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

Le gestionnaire de projets (Phase 04) : la liste de tous les projets, leur vue détaillée, l'ouverture dans un éditeur ou l'explorateur, les tags et l'activité. La recherche des projets sur les disques est décrite dans [DISCOVERY.md](./DISCOVERY.md).

## Liste (*Projects*)

Le catalogue entier (tous statuts) est lu une fois, page par page, puis filtré, trié et regroupé dans la page (`features/projects/catalog.ts`) : avec 1 000 projets, filtrage, recherche et tri prennent moins de 100 ms (vérifié par un test).

| Fonction | Détail |
|---|---|
| Vues | *Projects* (actifs, disparus et disque débranché), *Missing*, *Archived*, *Hidden* |
| Recherche | Floue (les caractères dans l'ordre, sous-chaînes et débuts de mots favorisés), sur le nom, le chemin, les tags et la description ; caractères trouvés en gras ; délai de 80 ms. Les meilleurs résultats d'abord |
| Filtres combinables | Favoris, ouverts ces 7 derniers jours, tags, langages, technologies, disques, sur GitHub ou non, état Git (modifié, en avance, en retard, conflits, propre) |
| Tris | Nom, dernière ouverture, dernière modification, date de découverte, langage, état Git ; croissant ou décroissant ; les favoris toujours en tête |
| Regroupements | Aucun, langage, tag (le premier), disque, dossier parent, propriétaire GitHub, statut |
| Affichage | Liste dense (colonnes redimensionnables) ou cartes |
| Vues sauvegardées | Filtres, tri et regroupement sous un nom (menu *Views*) |
| Sélection multiple | Ctrl et Maj ; barre d'actions groupées (favoris, tags, archiver, masquer, restaurer, retirer, ouvrir dans l'éditeur ou l'explorateur) |

La disposition, les filtres, le tri, le regroupement et les vues sauvegardées sont gardés d'une session à l'autre (`localStorage`, clé `nexora.projects.list`) ; le texte de recherche ne l'est pas.

**Menu d'un projet** (clic droit, bouton « ⋯ », cartes) : ouvrir dans l'éditeur, afficher dans l'explorateur, ouvrir dans le terminal, favori, tags (cocher, « New tag… »), archiver, masquer, restaurer, exclure le dossier des analyses, retirer de NEXORA, supprimer de l'ordinateur. Un projet disparu propose « Locate the folder… » (choisir le dossier où il a été déplacé : `Relocate`) et le retrait.

**États** : liste vide au premier lancement ou pendant la recherche, aucun résultat (bouton « Clear the filters »), vue vide, badge *Drive unplugged* pour un disque débranché, badge *Missing*.

**Raccourcis** : `Ctrl+P` (aller à un projet, recherche floue), et sur la ligne active : `Entrée` (ouvrir), `F` (favori), `Ctrl+Entrée` (ouvrir dans l'éditeur), ``Ctrl+` `` (terminal). `Alt+←` / `Alt+→` reviennent en arrière et en avant dans la navigation.

## Retrait

« Remove from NEXORA… » (un ou plusieurs projets) retire les projets du catalogue avec leurs données dérivées (état Git, technologies, tags, modules, activité). **Les fichiers sur le disque ne sont jamais touchés** (vérifié par un test). L'option « Ne plus les détecter », cochée par défaut, enregistre leurs chemins dans les projets masqués : la recherche ne les ajoute plus (ils se réaffichent dans *Settings › Projects*). Les tâches et les notes n'existent pas encore : le choix de les détacher ou de les supprimer arrivera avec ces modules.

## Statuts

| Statut | Effet |
|---|---|
| Favori | Épinglé dans la barre latérale, en tête de liste, surveillé en direct |
| Archivé | Absent de la vue par défaut, visible dans *Archived* et trouvé par `Ctrl+P` |
| Masqué | Visible seulement dans *Hidden* |
| Disparu, disque débranché | Donnés par la découverte ; ne se changent pas à la main |

## Tags

Nom unique sans tenir compte de la casse (40 caractères au plus), couleur facultative. Depuis un projet : cocher, décocher, créer. Dans *Settings › Projects › Tags* : renommer et recolorer pour tous les projets, fusionner un tag dans un autre (ses projets reçoivent l'autre tag), supprimer. Renommer vers un nom déjà pris donne `TAG_NAME_TAKEN` : il faut fusionner.

## Ouverture

`ProjectsService.Open(id, "editor" | "explorer")` vérifie que le dossier existe, puis :

- **éditeur** : celui du projet (onglet *Settings*), sinon l'éditeur par défaut (*Settings › General › Code editor*), sinon le premier trouvé ; `EDITOR_NOT_FOUND` s'il n'y en a aucun ;
- **explorateur** : le dossier est montré dans l'Explorateur de Windows (`SHOpenFolderAndSelectItems`).

L'ouverture met à jour la dernière ouverture, écrit l'activité et publie `projects.opened`.

**Éditeurs détectés** (`internal/editors`, détection relancée à chaque usage) :

| Éditeur | Recherche | Arguments |
|---|---|---|
| Visual Studio Code | `%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe`, `%ProgramFiles%\Microsoft VS Code\Code.exe` | dossier ; fichier : `dossier --goto fichier:ligne:colonne` |
| Cursor | `%LOCALAPPDATA%\Programs\cursor\Cursor.exe` | comme VS Code |
| IDE JetBrains (IntelliJ IDEA, GoLand, WebStorm, PyCharm, Rider, CLion, PhpStorm, RustRover, RubyMine, DataGrip) | `%ProgramFiles%\JetBrains\*\bin`, `%LOCALAPPDATA%\Programs\*\bin`, applications de la Toolbox ; la version la plus récente | dossier ; fichier : `dossier --line N --column C fichier` |
| Visual Studio | `%ProgramFiles%\Microsoft Visual Studio\*\*\Common7\IDE\devenv.exe` | dossier ; fichier : `/Edit fichier` |
| Sublime Text | `%ProgramFiles%\Sublime Text\sublime_text.exe` | dossier ; fichier : `dossier fichier:ligne:colonne` |
| Ligne de commande personnalisée | `editor.customCommand` : chemin absolu d'un `.exe`, puis les arguments avec `{path}` (dossier), `{file}`, `{line}`, `{column}` ; sans variable, le dossier est ajouté à la fin | celle de l'utilisateur |

Le script `code.cmd` n'est jamais utilisé : un fichier batch passe par `cmd.exe`, qui interpréterait un chemin piégé. Les programmes sont lancés détachés (`process.Runner.Launch`), sans shell, arguments séparés. Les chemins de fichiers cliqués dans le terminal s'ouvrent avec le même éditeur.

## Vue d'un projet

`/projects/$id/<onglet>` : en-tête (logo du langage, nom, favori, statut, dépôt GitHub, langage, chemin avec copie, branche ; ouvrir dans l'éditeur, l'explorateur, le terminal ; menu du projet) et onglets. Le projet est partagé par tous les onglets (`ProjectContext`). Le dernier onglet de chaque projet est retenu (`nexora.projects.tabs`) et rouvert depuis la liste ou `Ctrl+P`.

| Onglet | Contenu |
|---|---|
| *Overview* | Description et notes courtes, technologies et langage, monorepo, état Git (branche, avance, retard), dépôt GitHub (lien), activité récente ; tâches et notes : « bientôt disponible » |
| *Files*, *Git*, *GitHub*, *Tasks*, *Notes* | « Bientôt disponible », avec ce que le module apportera |
| *Terminals* | Ouvre le terminal dans le dossier du projet |
| *Settings* | Nom affiché (le dossier reste la référence), description, notes courtes, éditeur, couleur ; tags ; statut (actif, archivé, masqué) ; retrait. Profils de terminal, commandes et variables d'environnement : à venir |

## Activité et dernière modification

L'activité (`recent_activity`) garde les ouvertures et les terminaux ouverts dans un projet (le commit viendra avec les opérations Git), 90 jours (purge quotidienne). Elle est stockée sous forme de type et de paramètres, traduits par l'interface.

La dernière modification est la date la plus récente des fichiers de l'échantillon du langage (lue dans la liste des dossiers, sans ouvrir de fichier), en tâche de fond ; elle ne recule jamais.

## Migration vers Rust

- Le module devient le crate `nexora-projects` (catalogue, tags, statuts, éditeurs) ; la vue *Projects* est une vue GPUI.
- La liste est virtualisée (`uniform_list` de GPUI) ; la recherche floue utilise `nucleo-matcher`, avec le même surlignage des correspondances.
- Les raccourcis (`Ctrl+P`, `F`, `Entrée`, `Ctrl+Entrée`, `Ctrl+`` `), les vues sauvegardées et les actions groupées sont repris à l'identique.
