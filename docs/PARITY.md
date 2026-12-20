# Grille de parité Go → Rust

> Tâche MIG-130 de la migration vers Rust (terminée le 2026-12-18). Chaque ligne de [Documentation.md](../Documentation.md) qui décrit la version Go a été comparée à la version Rust, écran par écran et service par service. Les écarts trouvés ont été corrigés ; ceux qui restent sont des différences voulues, listées en section 3.

Vérification du 2026-12-18, sur la machine de développement (Windows 11), avec la base de test de la version Rust et les dépôts réels de l'ordinateur.

## 1. Méthode

- **Fonctions** : pour chaque ligne du tableau « État du projet » et de l'architecture (shell, design system, découverte, projets, Git, GitHub, terminal, paramètres, sauvegardes, tâches de fond, logs), l'écran Go et l'écran Rust ont été ouverts côte à côte, puis chaque action essayée dans la version Rust (captures d'écran, saisie au clavier et à la souris).
- **Textes** : `cargo xtask i18n-check --unused` liste les clés du catalogue que le code Rust n'utilise pas. Chaque clé restante a été rapprochée de son usage dans le frontend React : soit la fonction manquait (corrigée), soit la version Rust l'exprime autrement (section 3).
- **Paramètres** : les 45 clés de la section « Paramètres » sont toutes définies dans `nexora-settings` et lues par le code Rust (contrôle automatique : chaque constante doit avoir au moins un usage hors de sa définition).
- **Raccourcis** : les dix lignes du tableau des raccourcis existent dans `commands.rs` ou `nav.rs`, avec les mêmes touches.

## 2. Résultat par domaine

| Domaine | État | Corrigé pendant la vérification |
|---|---|---|
| Shell (barre latérale, barres du haut et de statut, palette, raccourcis, panneaux, historique) | Parité | « Aller à un projet » (`Ctrl+P`), commandes d'actualisation et d'analyse d'un dossier, favoris épinglés dans la barre latérale, terminaux en cours dans la barre de statut, confirmation de fermeture quand un terminal travaille, dialogues modaux placés par rapport à la fenêtre |
| Design system et composants | Parité | Détails techniques repliables des états d'erreur, liste déroulante avec recherche (remplace le `Combobox`), liste déroulante qui ne se rouvre plus après un choix à la touche Entrée |
| Découverte des projets | Parité | — |
| Liste des projets (filtres, tri, vues, sélection, actions groupées) | Parité | Filtre par technologie, noms accessibles de la barre de sélection |
| Vue d'un projet (onglets, vue d'ensemble, paramètres) | Parité | Carte Commandes de la vue d'ensemble, nom accessible des onglets |
| Étiquettes | Parité | Gestion dans Paramètres › Projets (renommer, couleur, fusionner, supprimer) |
| Git (modifications, historique, branches, stashes, conflits, identité, opérations) | Parité | Sélecteur de branche (`Ctrl+Shift+B`), branches récentes, « Nouvelle branche depuis… », options des dialogues de branche (passer sur la branche, publier après renommage, nom vérifié pendant la saisie), badge « Merge », ouverture d'un fichier dans l'éditeur, en-tête avec date du fetch et dernier commit |
| GitHub (connexion, dépôts, dépôt courant, détails d'un dépôt, clone, création, publication) | Parité | Confirmation avant d'ouvrir un lien vers GitHub (adresse montrée, `https` vers `github.com` seulement), détails d'un dépôt dans la section GitHub et non plus dans un onglet du projet, recherche dans la liste des dépôts de l'onglet Dépôt courant |
| Terminal (sessions, onglets, volets, profils, commandes, restauration, recherche) | Parité | Bouton de recherche dans la barre d'outils, message dédié quand aucun shell n'est trouvé |
| Paramètres | Parité | Sections Terminal et Éditeur, paramètre `advanced.logLevel` appliqué |
| Sauvegardes, tâches de fond, logs, secrets | Parité | — |
| Base de données | Parité | Migrations compatibles avec la base de la version Go (MIG-035) |

## 3. Différences voulues

Ces écarts ne manquent à aucun usage : la version Rust fait la même chose autrement, ou mieux.

| Version Go | Version Rust | Raison |
|---|---|---|
| Point d'état GitHub dans la barre du haut | Entrée GitHub de la barre de statut (compte, hors ligne, connexion expirée, quota) | Plus d'informations, au même endroit que les autres états |
| Bouton « Notifications » avec compteur | Absent | Le module de notifications n'existe pas dans la version Go (`internal/notifications` ne contient que sa description) : rien à reprendre |
| Dialogue « Mettre de côté (stash) » | Formulaire toujours visible dans l'onglet Stashes | Une étape de moins |
| Identité Git : choix « global » ou « ce dépôt » par boutons radio | Interrupteur « Tous les dépôts (configuration globale) » | Deux choix seulement |
| Checkout avec des modifications : boutons « Les laisser » et « Les emporter » | Confirmation avec la case « Les laisser sur <branche> » | Même choix, dialogue de confirmation commun |
| Consentement d'une commande : « Dossier du projet », « Shell du profil » | Dossier et shell réels affichés | Plus précis |
| Lancement depuis la vue d'ensemble dans le panneau des terminaux | Lancement dans l'onglet Terminaux du projet | L'onglet montre la sortie et le bouton Redémarrer |
| Liste des raccourcis propre au terminal | Liste générale des raccourcis (`Ctrl+/`), qui contient ceux du terminal | Une seule liste |
| Erreur de lecture des informations de build sur le tableau de bord | Aucune erreur possible | La version Rust lit ces informations dans le binaire, sans appel à un service |

## 4. Test de migration d'une vraie installation (MIG-134)

Fait le 2026-12-18 avec la version Go compilée depuis ce dépôt (`go build -tags production ./cmd/nexora`) et la version Rust, sur une copie d'une vraie base (dossier choisi par `NEXORA_DATA_DIR`, coffre système partagé) :

1. Base du 2026-12-16 (schéma 10 : 16 projets, compte GitHub) ouverte par la version Go, qui la migre au schéma 11 ; deux terminaux ouverts, une commande tapée, thème clair et accent vert choisis, attente de la sauvegarde de la sortie (chaque minute), fermeture normale.
2. Même dossier ouvert par la version Rust : aucune migration à appliquer, aucun avertissement ni erreur dans le journal ; 19 projets, thème clair et accent vert, compte GitHub connecté (jeton lu dans le coffre), recherche des dépôts GitHub terminée ; les deux terminaux rouverts dans leur dossier, la sortie de la version Go au-dessus de « sortie restaurée ».
3. Base de schéma 10 ouverte directement par la version Rust : sauvegarde `nexora-v10-…` puis migration 10 → 11.
4. Retour en arrière : la version Go rouvre le dossier après la version Rust (mêmes terminaux et compte).
5. `PRAGMA integrity_check` et `foreign_key_check` sans erreur après ces échanges.
6. Défaut trouvé ensuite à l'installation (MIG-140) et corrigé : un terminal que la version Go a sauvegardé sans contenu (`NULL`, sortie pas encore enregistrée ou `terminal.restoreContent` désactivé) faisait échouer la lecture de toute la disposition, et aucun terminal n'était restauré. Test `a_go_session_saved_without_its_screen_reads`.

Comme dans xterm.js, la console de Windows efface l'écran au démarrage du shell : la sortie restaurée passe dans l'historique quand elle est courte, et se lit en remontant.

## 5. Suite

Les mesures de performance (MIG-131), la revue de sécurité (MIG-132), le parcours au clavier et au Narrateur de chaque vue (MIG-133) et le test de migration d'une vraie installation (MIG-134, section 4) complètent la vérification avant la bascule (R13).
