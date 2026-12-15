# Changelog

Toutes les modifications notables de ce projet sont consignées dans ce fichier.

Le format suit [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/) et le projet adhère au [versionnage sémantique](https://semver.org/lang/fr/).

## [Non publié]

### Ajouté

- Application desktop NEXORA (Go, Wails v3) : fenêtre principale qui retient sa taille et sa position, instance unique.
- Interface React en anglais et en français, choisie selon la langue du système.
- Base de données SQLite locale avec migrations automatiques.
- Shell de l'application : barre latérale personnalisable (ordre, entrées masquées), barre du haut, barre de statut, panneaux inférieur et latéral redimensionnables ; disposition conservée entre les lancements.
- Thèmes sombre et clair (ou celui du système), couleur d'accent au choix, option de réduction des animations.
- Palette de commandes (Ctrl+K) et raccourcis clavier, avec leur liste (Ctrl+/).
- Paramètres de langue et d'apparence ; changement de langue sans redémarrage. Les préférences sont enregistrées dans la base de données.
- Fichier de log quotidien (conservé 14 jours) dont les tokens et mots de passe sont masqués ; niveau de log réglable sans redémarrage.
- Sauvegarde automatique de la base avant chaque mise à jour de son schéma ; une base créée par une version plus récente n'est jamais modifiée et un message explique pourquoi l'application ne démarre pas.
- Tâches de fond affichées dans la barre de statut, avec pause, reprise et annulation.
- Une vue en erreur affiche un message et un bouton pour réessayer au lieu de vider la fenêtre.
- Découverte des projets : NEXORA parcourt tout l'ordinateur (ou les dossiers choisis), en lecture seule et à priorité basse, et liste les dépôts Git (dont GitHub), les worktrees, les sous-modules et les projets sans Git, avec leur branche, leur remote et leurs technologies. Les dossiers système, les caches et les dépendances sont ignorés ; un fichier `.nexora-ignore` exclut un dossier. Le scan peut être mis en pause, repris ou annulé.
- Assistant de premier lancement pour choisir quoi analyser, vue *Projects › Discovery* (projets trouvés, disques, historique des scans) et état du scan dans la barre de statut.
- Les clones d'un même dépôt sont signalés ; un projet dont le dossier a disparu est marqué comme tel, jamais supprimé.
- Outillage de développement : commandes Task, lint, tests, intégration continue.
