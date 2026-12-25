# Paramètres et raccourcis clavier

Le champ de recherche des paramètres cherche dans toutes les sections. Un paramètre que vous avez changé a un bouton qui lui rend sa valeur par défaut.

| Section | Ce qu’elle contient |
|---|---|
| Général | Langue, démarrage avec Windows, première page, éditeur de code |
| Apparence | Thème, couleur d’accent, taille de l’interface et du texte, barre latérale |
| Projets | Où chercher, exclusions, tags |
| Espaces de travail | Créer, ordonner, copier, exporter |
| Git, GitHub | Comportement de Git, clé Gemini, comptes et autorisations |
| Terminal | Shell par défaut, police, profils |
| Notifications | Quoi montrer, et où |
| Raccourcis clavier | Tous les raccourcis, à changer, exporter et importer |
| Confidentialité | Ce qui est gardé, et comment l’effacer |
| Stockage | Place occupée, sauvegardes, réinitialisation |
| Mises à jour | Version, canal, nouveautés |
| Avancé | Export et import des paramètres, logs, fichier de diagnostic |

*Extensions* désactive les parties de NEXORA que vous n’utilisez pas, et active celles qui attendent votre demande, comme Docker. Leurs données sont conservées.

## Installer une extension

Dans la page *Extensions*, *Installer une extension…* ouvre un fichier `.dwx`. NEXORA montre son auteur et ce qu’elle demande avant de l’installer. Elle s’exécute à part et n’obtient que ce que vous avez accepté.

- NEXORA ne vérifie pas qui est l’auteur : n’installez que des fichiers dont la provenance est sûre. La mention « sensible » signale une autorisation à regarder de près.
- Ses pages et ses commandes sont dans sa carte et dans la palette (`Ctrl+K`).
- *Détails* permet de retirer une autorisation. *Supprimer* efface l’extension et ses données.
- Pour la mettre à jour, installez le nouveau fichier : il doit venir du même auteur.

## Raccourcis principaux

| Touches | Action |
|---|---|
| `Ctrl+K` | Palette |
| `Ctrl+Maj+P` | Commandes |
| `Ctrl+P` | Aller à un projet ; dans un projet, à un fichier |
| `Ctrl+Maj+F` | Page de recherche |
| `Ctrl+/` | Liste des raccourcis |
| `Ctrl+B`, `Ctrl+J`, `Ctrl+Alt+B` | Barre latérale, panneau du bas, panneau de détails |
| `Alt+Gauche`, `Alt+Droite` | Retour, suivant |
| `Ctrl+Maj+T` | Nouveau terminal |
| `Ctrl+Maj+B` | Branches |
| `Ctrl+Maj+N`, `Ctrl+Alt+N`, `Ctrl+Alt+S` | Nouvelle tâche, note, nouveau snippet |
| `Ctrl+Alt+W` | Changer d’espace de travail |
| `Ctrl++`, `Ctrl+-`, `Ctrl+0` | Taille de l’interface |

## Passer à un autre ordinateur

*Paramètres › Avancé* exporte les paramètres dans un fichier. Les chemins, les commandes et les secrets n’y sont pas : réglez-les de nouveau sur l’autre ordinateur. Les tâches et les notes n’y sont pas non plus : exportez les notes depuis leur page. *Paramètres › Stockage* sauvegarde toute la base.
