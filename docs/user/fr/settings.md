# Paramètres et raccourcis clavier

Le champ de recherche des paramètres cherche dans toutes les sections. Un paramètre que vous avez changé a un bouton qui lui rend sa valeur par défaut.

| Section | Ce qu’elle contient |
|---|---|
| Général | Langue, démarrage avec Windows, première page, options de l’éditeur |
| Apparence | Thème, couleur d’accent, taille de l’interface et du texte, barre latérale |
| Projets | Où chercher, exclusions, tags |
| Espaces de travail | Créer, ordonner, copier, exporter |
| Git, GitHub | Comportement de Git, clé Gemini, comptes et autorisations |
| Terminal | Shell par défaut, police, profils |
| Notifications | Quoi montrer, et où |
| Raccourcis clavier | Tous les raccourcis, à changer, exporter et importer |
| Confidentialité | Ce qui est gardé, et comment l’effacer |
| Stockage | Place occupée, sauvegardes, réinitialisation |
| Synchronisation | Vos autres ordinateurs, les équipes |
| Mises à jour | Version, canal, nouveautés |
| Avancé | Export et import des paramètres, logs, fichier de diagnostic |

La page *Extensions* installe et désinstalle les parties de NEXORA, comme Docker. Leurs données sont conservées.

## Installer une extension

Dans la page *Extensions*, choisissez une extension sous *Disponibles*, puis *Installer*. *Installer depuis un fichier…* ouvre un fichier `.dwx`. NEXORA montre son auteur et ce qu’elle demande avant de l’installer. Elle s’exécute à part et n’obtient que ce que vous avez accepté. La note vient des comptes du site de NEXORA, où vous pouvez donner la vôtre.

- NEXORA ne vérifie pas qui est l’auteur d’un fichier : n’installez que des fichiers dont la provenance est sûre. La mention « sensible » signale une autorisation à regarder de près.
- Ses pages et ses commandes sont dans son détail et dans la palette (`Ctrl+K`).
- Son détail permet de retirer une autorisation. *Désinstaller* efface l’extension et ses données.
- *Mettre à jour* apparaît quand le catalogue a une version plus récente. Pour un fichier, installez le nouveau : il doit venir du même auteur.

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

## Plusieurs ordinateurs

*Paramètres › Synchronisation* garde les mêmes tâches, notes, snippets et paramètres sur vos ordinateurs. Il faut un dossier qu’ils partagent déjà, sur OneDrive ou un lecteur réseau.

1. Sur le premier, *Synchroniser cet ordinateur*, choisissez le dossier et laissez la clé vide.
2. *Copier la clé*, et gardez-la dans un gestionnaire de mots de passe : sans elle, le dossier est illisible.
3. Sur les autres, choisissez le même dossier et collez la clé.

NEXORA synchronise toutes les deux minutes. Si la même chose a changé à deux endroits, le changement le plus récent reste. Les chemins, les commandes et les secrets ne partent jamais.

## Partager avec une équipe

*Ajouter une équipe* fait de même avec un dossier commun, sa clé et un nom. Rien n’y va de lui-même : partagez une note, un snippet ou un espace de travail depuis son menu (clic droit). Chaque membre peut le modifier. Si vous arrêtez le partage, chacun garde sa copie.

Qui a la clé et le dossier peut tout lire. Pour écarter quelqu’un, faites un nouveau dossier avec une nouvelle clé.

## Passer à un autre ordinateur

*Paramètres › Avancé* exporte les paramètres dans un fichier. Les chemins, les commandes et les secrets n’y sont pas : réglez-les de nouveau sur l’autre ordinateur. Les tâches et les notes n’y sont pas non plus : exportez les notes depuis leur page. *Paramètres › Stockage* sauvegarde toute la base.
