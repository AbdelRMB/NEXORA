# Campagne de régression

À dérouler sur chaque release candidate, avec l'installateur qui sera publié. Copier la liste dans une note datée, noter la version, l'ordinateur et chaque écart ; une ligne en échec bloque la version, sauf décision écrite dans les notes de version.

## 1. Contrôles automatiques

- [ ] `cargo xtask lint` et `cargo xtask test`
- [ ] `cargo xtask e2e` (anglais, français, pseudo-langue)
- [ ] `cargo xtask visual`, comparé à la version précédente
- [ ] `cargo xtask installer-test`
- [ ] `cargo test -p nexora-e2e --test endurance -- --ignored --nocapture` avec `NEXORA_ENDURANCE_MINUTES=60`
- [ ] `cargo deny check` et `cargo audit`
- [ ] `cargo xtask coverage --strict`

## 2. Installation (machine virtuelle propre, sans outils de développement)

Une ligne par système : Windows 10 22H2, Windows 11 23H2, 24H2.

- [ ] Installation par utilisateur avec un compte standard, sans demande d'élévation
- [ ] Installation pour l'ordinateur, puis premier démarrage depuis un autre compte
- [ ] Nom d'utilisateur avec un espace et un accent
- [ ] Mise à jour depuis la version stable précédente : données, terminaux et paramètres conservés
- [ ] Mise à jour proposée par l'application, de la release candidate précédente à celle-ci
- [ ] Manifeste modifié à la main sur un serveur d'essai : mise à jour refusée
- [ ] Un lien `nexora://` depuis le navigateur ouvre la bonne page
- [ ] Désinstallation sans la case, réinstallation : données retrouvées
- [ ] Désinstallation avec la case : dossiers et entrées du Gestionnaire d'identification supprimés
- [ ] Version signée : `signtool verify /pa /all` sur l'application, l'installateur et `uninstall.exe`
- [ ] Windows Defender actif : aucun blocage à l'installation ni pendant la recherche des projets

## 3. Affichage

- [ ] Échelles 100 %, 150 % et 200 % ; passage d'un écran à un autre d'échelle différente
- [ ] Fenêtre à sa taille minimale : aucun texte coupé sur les pages principales
- [ ] Thèmes sombre, clair et système ; Windows en anglais et en français
- [ ] Parcours au clavier seul, puis avec le Narrateur

## 4. Modules

### Projets

- [ ] Première recherche sur tout l'ordinateur, mise en pause puis reprise
- [ ] Dossier exclu ignoré ; dossier OneDrive « en ligne seulement » non téléchargé
- [ ] Projet déplacé dans l'Explorateur : relié à son nouveau dossier
- [ ] Projet supprimé : dans la Corbeille, restaurable

### Git

- [ ] Commit d'une partie d'un fichier, amend, annulation du dernier commit
- [ ] Pull, push et fetch en HTTPS et en SSH ; identifiants absents : message clair, sans blocage
- [ ] Merge et rebase avec conflit, résolus puis abandonnés
- [ ] Modification abandonnée, puis récupérée
- [ ] Git 2.30 et la dernière version

### GitHub (compte d'essai)

- [ ] Connexion, révocation sur github.com, reconnexion
- [ ] Pull request créée, relue, fusionnée ; issue créée, commentée, fermée
- [ ] Workflow relancé, logs lus
- [ ] Réseau coupé puis rétabli : dernières informations visibles, reprise sans redémarrage

### Terminaux

- [ ] Windows PowerShell 5.1, PowerShell 7, invite de commandes, Git Bash, WSL
- [ ] Une application plein écran (`vim`, `htop`), une longue sortie, un copier-coller de plusieurs lignes
- [ ] Fermeture avec un programme en cours : confirmation, puis aucun processus restant
- [ ] Terminaux retrouvés après un redémarrage

### Fichiers et éditeur

- [ ] Fichiers en UTF-8, UTF-16 et avec fins de ligne `LF` et `CRLF` : enregistrés sans changement d'encodage
- [ ] Fichier modifié à l'extérieur pendant une modification
- [ ] Serveur de langage absent, présent, arrêté de force

### Tâches, notes, snippets

- [ ] Création, recherche, corbeille, restauration
- [ ] Rappel affiché à l'heure ; tâche récurrente terminée
- [ ] Notes exportées puis importées à l'identique

### Espaces de travail, recherche, notifications

- [ ] Changement d'espace : disposition et terminaux propres à chacun
- [ ] Palette et page de recherche sur chaque type de résultat
- [ ] Notification de Windows : le clic ouvre le bon élément

### Paramètres et données

- [ ] Export des paramètres, import sur un autre compte
- [ ] Sauvegarde, restauration, réinitialisation
- [ ] Fichier de diagnostic relu : ni secret, ni nom d'utilisateur

## 5. Résultat

| Version | Date | Systèmes | Écarts | Décision |
|---|---|---|---|---|
