# Confidentialité et sécurité

## Ce qui reste sur votre ordinateur

Tout : la liste des projets, les tâches, les notes, les snippets, les paramètres et les statistiques sont dans une base locale. NEXORA n’a ni compte, ni serveur qui reçoit vos données, ni télémétrie.

| Quoi | Où |
|---|---|
| Base, paramètres, sauvegardes | `%APPDATA%\NEXORA` |
| Logs et fichiers temporaires | `%LOCALAPPDATA%\NEXORA` |
| Connexion GitHub, clé Gemini, variables secrètes | Gestionnaire d’identification de Windows |

## Ce qui passe par le réseau

- GitHub, quand vous utilisez ses fonctions ou une fois connecté.
- Le serveur des mises à jour, pour chercher une nouvelle version. Cela se désactive dans *Paramètres › Mises à jour*.
- deps.dev (Google), seulement si vous avez accepté et appuyez sur *Vérifier les versions* : les noms et versions des dépendances publiques du projet.
- Google Gemini, seulement si vous avez ajouté une clé et appuyez sur ✨ : les modifications indexées pour rédiger un message, ou un commit ou une sortie de terminal qui vous est montré avant l’envoi.
- Le même serveur, pour le catalogue, quand vous ouvrez la page *Extensions*.
- Les domaines demandés par une extension que vous avez installée, si vous l’avez accepté.
- GitLab, Bitbucket ou le serveur GitLab de vos projets, si vous avez activé ce module.
- Le dossier de synchronisation, si vous en avez choisi un : vos données y sont chiffrées avec une clé que seuls vos ordinateurs ou votre équipe ont.
- Les clusters Kubernetes dont vous choisissez le contexte, par votre `kubectl`.
- Les bases de données que vous avez ajoutées, quand vous ouvrez leur page.
- Les serveurs de vos requêtes HTTP, quand vous appuyez sur *Envoyer*.
- Les remotes de vos dépôts, par Git : fetch, pull et push.
- Ce que font d’eux-mêmes les programmes lancés dans un terminal et les serveurs de langage.

## Effacer

- *Paramètres › Confidentialité* efface l’historique de recherche, les notifications, les statistiques, ou toutes les connexions et les clés.
- *Paramètres › Stockage* réinitialise NEXORA.
- Le désinstallateur peut tout supprimer.

## Liens

Un lien `nexora://` peut venir de n’importe quelle page ou document. Il ne peut que montrer une page de NEXORA : il ne peut ni lancer une commande, ni modifier des données, ni ouvrir un fichier.

## Signaler une faille

Suivez la [politique de sécurité](../../../SECURITY.md) du projet. N’ouvrez pas d’issue publique.
