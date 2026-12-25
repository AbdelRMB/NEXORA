# Dépannage et questions

## Un projet manque dans la liste

- Il lui faut un remote GitHub pour être trouvé tout seul. Sinon, utilisez *Ajouter un dossier*.
- *Paramètres › Projets › Ce dossier serait-il ignoré ?* dit si une exclusion s’applique.
- Les lecteurs réseau et amovibles ne sont pas parcourus par défaut.
- Vous l’avez peut-être retiré de NEXORA : *Paramètres › Projets › Projets masqués*.

## Git est introuvable

Installez [Git for Windows](https://git-scm.com), puis redémarrez NEXORA.

## Le push ou le pull échoue à cause de l’authentification

Git utilise ses propres identifiants, pas la connexion GitHub de NEXORA. Lancez `git fetch` dans un terminal : Git Credential Manager ouvre le navigateur si besoin. Avec SSH, vérifiez que votre clé est dans l’agent SSH.

## « Git refuse ce dépôt car le dossier appartient à un autre utilisateur »

C’est une protection de Git. Si vous faites confiance au dossier, lancez `git config --global --add safe.directory <dossier>` dans un terminal.

## L’application ne démarre pas

Si la base est abîmée ou vient d’une version plus récente, un message le dit. Installez la dernière version. Les sauvegardes quotidiennes sont dans `%APPDATA%\NEXORA\backups`.

## Restaurer une sauvegarde

*Paramètres › Stockage › Sauvegardes* les liste. Restaurer remplace les données actuelles, après les avoir sauvegardées, et redémarre NEXORA.

## Signaler un problème

*Paramètres › Avancé › Fichier de diagnostic* écrit un fichier texte : versions, paramètres changés et fin des logs, avec les secrets et le nom de votre dossier masqués. Rien n’est envoyé. Relisez-le, puis joignez-le à votre issue sur GitHub si son contenu vous convient.

## Questions

**NEXORA modifie-t-il mes fichiers quand il cherche des projets ?** Non. Il ne lit que le nom des dossiers et quelques petits fichiers.

**Puis-je l’utiliser au travail ?** La licence autorise un usage non commercial. Tout autre usage demande l’accord écrit du propriétaire ; voir la [licence](../../../LICENSE).

**Fonctionne-t-il avec GitLab ou Bitbucket ?** Git fonctionne avec n’importe quel remote pour un projet que vous avez ajouté. L’extension *GitLab et Bitbucket* montre en plus leurs merge requests, issues et pipelines, sans rien modifier. Les autres fonctions en ligne n’existent que pour GitHub.

**Fonctionne-t-il sous Linux ou macOS ?** Pas encore.
