# Projets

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
| Sélection multiple | Ctrl et Maj ; barre d'actions groupées (favoris, tags, archiver, masquer, restaurer, retirer, afficher dans l'explorateur) |

La disposition, les filtres, le tri, le regroupement et les vues sauvegardées sont gardés d'une session à l'autre (`localStorage`, clé `nexora.projects.list`) ; le texte de recherche ne l'est pas.

**Menu d'un projet** (clic droit, bouton « ⋯ », cartes) : afficher dans l'explorateur, ouvrir dans le terminal, favori, tags (cocher, « New tag… »), archiver, masquer, restaurer, exclure le dossier des analyses, retirer de NEXORA, supprimer de l'ordinateur. Un projet disparu propose « Locate the folder… » (choisir le dossier où il a été déplacé : `Relocate`) et le retrait.

**États** : liste vide au premier lancement ou pendant la recherche, aucun résultat (bouton « Clear the filters »), vue vide, badge *Drive unplugged* pour un disque débranché, badge *Missing*.

**Raccourcis** : `Ctrl+P` (aller à un projet, recherche floue), et sur la ligne active : `Entrée` (ouvrir), `F` (favori), `Ctrl+Entrée` (onglet *Éditeur*), ``Ctrl+` `` (terminal). `Alt+←` / `Alt+→` reviennent en arrière et en avant dans la navigation.

## Retrait

« Remove from NEXORA… » (un ou plusieurs projets) retire les projets du catalogue avec leurs données dérivées (état Git, technologies, tags, modules, activité). **Les fichiers sur le disque ne sont jamais touchés** (vérifié par un test). L'option « Ne plus les détecter », cochée par défaut, enregistre leurs chemins dans les projets masqués : la recherche ne les ajoute plus (ils se réaffichent dans *Settings › Projects*). Leurs tâches et leurs notes restent, sans projet ; la case « Mettre aussi leurs tâches et leurs notes dans la corbeille », décochée par défaut, les envoie dans les corbeilles des tâches et des notes, d'où elles se restaurent.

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

NEXORA est l'éditeur : un projet, ou un fichier trouvé dans la palette, dans Git ou dans un terminal, s'ouvre dans l'onglet *Éditeur* du projet. *Afficher dans l'explorateur* vérifie que le dossier existe, puis le montre dans l'Explorateur de Windows (`SHOpenFolderAndSelectItems`).

L'ouverture met à jour la dernière ouverture, écrit l'activité et publie `projects.opened`.

## Vue d'un projet

Ouvrir un projet passe la fenêtre en **mode projet** : la barre latérale devient celle du projet, un onglet par ligne. La barre du haut permet de changer de projet (recherche, projets récents d'abord, même onglet gardé) et de revenir à la *Vue globale*. Les terminaux et leurs programmes continuent de tourner. Le dernier onglet de chaque projet est retenu et rouvert depuis la liste ou `Ctrl+P`. Dans sa propre fenêtre, un projet garde ses onglets en haut.

| Onglet | Contenu |
|---|---|
| *Overview* | Description, technologies et langage, monorepo, état Git (branche, avance, retard), dépôt GitHub (lien), activité récente |
| *Éditeur* | Arbre du projet avec l'état Git, recherche, favoris, aperçu des fichiers ; un fichier texte se modifie dans l'éditeur intégré et s'enregistre avec `Ctrl+S`, rien d'autre n'est écrit |
| *Git*, *Tasks*, *Notes* | Les pages de ces modules, pour ce seul projet |
| *Terminals* | Ouvre le terminal dans le dossier du projet |
| *Settings* | Nom affiché (le dossier reste la référence), description, couleur ; tags ; statut (actif, archivé, masqué) ; retrait. Profils de terminal, commandes et variables d'environnement : à venir |

## Activité et dernière modification

L'activité (`recent_activity`) garde les ouvertures et les terminaux ouverts dans un projet (le commit viendra avec les opérations Git), 90 jours (purge quotidienne). Elle est stockée sous forme de type et de paramètres, traduits par l'interface.

La dernière modification est la date la plus récente des fichiers de l'échantillon du langage (lue dans la liste des dossiers, sans ouvrir de fichier), en tâche de fond ; elle ne recule jamais.

## Migration vers Rust

- Le module devient le crate `nexora-projects` (catalogue, tags, statuts, éditeurs) ; la vue *Projects* est une vue GPUI.
- La liste est virtualisée (`uniform_list` de GPUI) ; la recherche floue utilise `nucleo-matcher`, avec le même surlignage des correspondances.
- Les raccourcis (`Ctrl+P`, `F`, `Entrée`, `Ctrl+Entrée`, `Ctrl+`` `), les vues sauvegardées et les actions groupées sont repris à l'identique.
