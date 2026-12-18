# ADR-0013 : Mises à jour automatiques depuis le serveur du propriétaire

- **Statut** : Accepté
- **Date** : 2026-12-18
- **Tâche** : REL-020

## Contexte

NEXORA s'installe avec un installateur NSIS (`cargo xtask package`) qui sait déjà remplacer une installation existante en gardant les données. Il manque un moyen pour l'application de savoir qu'une nouvelle version existe, de la récupérer et de l'installer, sans que l'utilisateur retourne chercher un installateur.

Contraintes :

- **Pas de dépendance à GitHub** pour la distribution : le propriétaire héberge les versions sur son propre serveur (un domaine, un serveur dédié).
- **Une fausse version ne doit jamais s'installer**, même si le serveur est compromis ou si la connexion est interceptée.
- Aucune donnée perdue : la base est migrée par la nouvelle version au démarrage ; elle doit pouvoir revenir en arrière.
- Les deux modes d'installation existent : pour tous les utilisateurs (`Program Files`, droits administrateur) et pour l'utilisateur courant (`%LOCALAPPDATA%\Programs`).

## Options envisagées

1. **Remplacer le binaire par l'application elle-même** (`self-replace`) : rapide, mais l'installation n'est plus à jour (version affichée dans *Applications installées*, raccourcis, désinstalleur) et un dossier `Program Files` n'est pas modifiable sans élévation.
2. **Télécharger l'installateur NSIS et le lancer en mode silencieux** : réutilise exactement le chemin d'installation testé (MIG-140) ; registre, raccourcis et désinstalleur restent cohérents ; l'élévation est demandée par Windows pour une installation machine, comme à la première installation.
3. **Hébergement sur GitHub Releases** : gratuit, mais lie la distribution à GitHub, ce que le propriétaire refuse.
4. **Hébergement statique sur le serveur du propriétaire** : deux fichiers par version, servis en HTTPS ; aucun service à faire tourner, aucune API.

## Décision

L'application **télécharge l'installateur NSIS depuis le serveur du propriétaire et le lance en mode silencieux** après s'être fermée (options 2 et 4).

- **Manifeste** : `latest.json` (canal stable) et `beta.json` (canal bêta) à la racine de l'adresse fixée à la compilation (`NEXORA_UPDATE_URL`). Ils contiennent une enveloppe `{ "payload": "<texte JSON>", "signature": "<hex>" }` : la signature porte sur les octets exacts du texte `payload`, qui décrit la version, la date, les notes en anglais et en français, et les deux installateurs (machine et utilisateur) avec leur nom de fichier, leur taille et leur empreinte SHA-256.
- **Signature** : ed25519 (`ed25519-dalek`). La clé publique est dans le dépôt (`build/update-key.pub`) et embarquée dans le binaire à la compilation. La clé privée est créée par `cargo xtask keygen` et rangée dans le coffre de Windows du poste de publication, avec une copie de secours hors du dépôt ; elle n'est jamais sur le serveur ni dans la CI. Un serveur compromis ne peut donc servir qu'une version déjà signée.
- **Téléchargement** : le nom de fichier de l'installateur est validé (aucune adresse libre : le fichier est cherché à côté du manifeste), la taille est plafonnée à celle du manifeste, le téléchargement reprend après une coupure (`Range`), l'empreinte est vérifiée avant tout lancement. HTTPS obligatoire, sauf vers `localhost` (tests).
- **Installation** : sur « Installer et redémarrer », l'application sauvegarde la base, note la version attendue, lance l'installateur (`/S /UPDATE`) par `nexora-process`, puis se ferme. L'installateur attend la fin de l'application, remplace les fichiers et relance NEXORA sans élévation. Au démarrage suivant, l'application compare sa version à la version attendue : succès annoncé, ou échec signalé (l'ancienne version reste installée et la sauvegarde permet de restaurer la base).
- **Portée** : seule une copie installée (dossier avec `uninstall.exe`) se met à jour ; une version de développement ou lancée depuis `target/` ne vérifie rien. Le mode (machine ou utilisateur) est déduit du dossier d'installation.

## Conséquences

- Publier une version : `cargo xtask release` construit les deux installateurs et signe le manifeste ; il reste à déposer les fichiers sur le serveur (`docs/UPDATES.md`). L'envoi automatique est la tâche REL-032.
- La perte de la clé privée empêche de publier une mise à jour acceptée par les versions installées : la copie de secours est obligatoire. Changer de clé demande une version de transition installée à la main.
- Une installation machine affiche la demande d'élévation de Windows à chaque mise à jour.
- Sans signature Authenticode (REL-010), SmartScreen peut avertir à la première installation ; les mises à jour silencieuses ne passent pas par SmartScreen.
- À revoir si des mises à jour différentielles deviennent nécessaires (installateur de plus de 50 Mo).
