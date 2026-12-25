# Installer et démarrer

## Ce qu’il faut

- Windows 10 (version 1809 ou plus récente) ou Windows 11, en 64 bits (x64).
- [Git for Windows](https://git-scm.com), version 2.30 ou plus récente, pour tout ce qui touche à Git. NEXORA démarre sans lui et vous dit ce qui manque.

## Installer

Il existe deux installateurs. Ils contiennent la même application :

| Installateur | Où il installe | Droits d’administrateur |
|---|---|---|
| `nexora-…-x64-user-setup.exe` | Votre compte seulement (`%LOCALAPPDATA%\Programs\NEXORA`) | Non |
| `nexora-…-x64-setup.exe` | Tous les comptes de l’ordinateur (`Program Files`) | Oui |

L’installateur propose un raccourci sur le bureau et les *Liens vers NEXORA* : un lien `nexora://` ouvre alors un projet ou une page. Un lien ne fait que montrer une page, il ne lance jamais rien.

### Version portable

L’archive `nexora-…-x64-portable.zip` s’utilise sans installation : décompressez-la, sur une clé USB par exemple, et lancez `nexora.exe`. Les données restent dans le dossier `nexora-data`, à côté du programme. Vos connexions, elles, restent dans le coffre de chaque ordinateur : il faut se connecter de nouveau ailleurs. Cette version ne se met pas à jour seule : remplacez `nexora.exe` par le nouveau.

### Si Windows vous avertit

Windows SmartScreen signale les applications qu’il ne connaît pas encore : *Windows a protégé votre ordinateur*. Ne continuez que si vous avez téléchargé l’installateur à l’adresse officielle du projet : choisissez *Informations complémentaires*, puis *Exécuter quand même*.

## Premier démarrage

1. NEXORA cherche sur les disques fixes de l’ordinateur les dépôts liés à GitHub. La recherche ne fait que lire : elle n’ouvre, ne modifie et n’envoie jamais vos fichiers. Pour la limiter à des dossiers choisis : *Paramètres › Projets*.
2. Les projets trouvés apparaissent dans *Projets* au fil de la recherche. Vous pouvez déjà travailler.
3. Connectez votre compte GitHub dans *Paramètres › GitHub* si vous voulez ses fonctions. C’est facultatif.

## Mises à jour

NEXORA cherche une mise à jour 30 secondes après son démarrage, puis une fois par jour, et la télécharge en arrière-plan. *Paramètres › Mises à jour* montre les nouveautés ; *Installer et redémarrer* sauvegarde vos données, installe, puis rouvre NEXORA. Chaque mise à jour est signée : si elle a été modifiée, elle est refusée. Le canal *Bêta* donne des versions plus récentes et moins éprouvées.

## Désinstaller

Supprimez NEXORA depuis la page *Applications installées* de Windows. Vos données sont conservées, sauf si vous cochez *Supprimer aussi mes données*. Cette case supprime définitivement la liste des projets, les tâches, les notes, les snippets, les paramètres, les sauvegardes et les connexions. Les dossiers de vos projets ne sont jamais supprimés.
