# Terminaux

`Ctrl+J` affiche les terminaux en bas de la fenêtre ; la page *Terminaux* et l’onglet *Terminaux* d’un projet les montrent en grand. `Ctrl+Maj+T` en ouvre un nouveau, dans le dossier du projet affiché.

## Shells et profils

NEXORA trouve PowerShell, Windows PowerShell, l’invite de commandes, Git Bash et les distributions WSL. *Paramètres › Terminal* choisit celui par défaut, la police et la mémoire gardée pour la sortie. Un profil garde un shell, un dossier, des variables et une commande de démarrage.

## Onglets et volets

| Action | Touches |
|---|---|
| Nouveau terminal | `Ctrl+Maj+T` |
| Fermer le terminal | `Ctrl+Maj+W` |
| Onglet suivant, précédent | `Ctrl+Tab`, `Ctrl+Maj+Tab` |
| Agrandir le volet | `Ctrl+Maj+Entrée` |
| Aller à un autre volet | `Alt+flèches` |
| Commande précédente, suivante | `Ctrl+Maj+Haut`, `Ctrl+Maj+Bas` |

Le menu d’un onglet le renomme, le met dans sa propre fenêtre ou exporte sa sortie en texte ou en page web. Au démarrage suivant, NEXORA propose de retrouver les terminaux avec leur sortie ; les programmes ne repartent pas tout seuls.

## Commandes enregistrées

Enregistrez les commandes d’un projet (build, tests, serveur…) dans son onglet *Terminaux*, puis lancez-les de là ou depuis la palette. NEXORA montre la commande exacte et demande votre accord la première fois, puis de nouveau si elle change.

## Expliquer une sortie

Avec votre clé Gemini (*Paramètres › Git*), le bouton ✨ de la barre explique la sélection ou la dernière commande. Le texte vous est montré, et part seulement si vous appuyez sur *Envoyer*.

## Intégration du shell (expérimentale)

Activée dans *Paramètres › Terminal*, elle montre si chaque commande a réussi, suit le dossier courant et vous prévient quand une longue commande se termine. Elle n’est automatique que pour PowerShell et Git Bash.

> [!NOTE]
> Fermer un terminal arrête les programmes qu’il a lancés. NEXORA demande d’abord si l’un d’eux tourne encore, et toujours avant de fermer la fenêtre avec des terminaux ouverts.
