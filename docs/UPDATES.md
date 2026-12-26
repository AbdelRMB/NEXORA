# Mises à jour automatiques

NEXORA se met à jour depuis un serveur de fichiers en HTTPS qui appartient au propriétaire du projet, sans passer par GitHub ([ADR-0013](./adr/0013-mises-a-jour.md)). Ce document explique comment préparer le serveur, créer la clé de signature et publier une version.

## Fonctionnement

1. 30 secondes après le démarrage, puis toutes les 24 heures (paramètre `updates.autoCheck`), l'application lit `latest.json` (canal stable) ou `beta.json` (canal bêta) à l'adresse fixée à la compilation (`NEXORA_UPDATE_URL`).
2. Elle vérifie la signature ed25519 du manifeste avec la clé publique embarquée. Une signature invalide arrête tout.
3. Si la version est plus récente, elle télécharge l'installateur correspondant à son mode d'installation (machine ou utilisateur), placé **à côté du manifeste** sur le serveur, puis vérifie sa taille et son empreinte SHA-256.
4. *Settings › Updates* et la barre de statut annoncent la mise à jour. « Installer et redémarrer » sauvegarde la base, lance l'installateur en mode silencieux (`/S /UPDATE`) et ferme NEXORA ; l'installateur attend sa fermeture, remplace l'exécutable et relance NEXORA.
5. Au démarrage suivant, NEXORA confirme la mise à jour, ou signale qu'elle ne s'est pas installée (la version précédente reste en place).

Une version de développement, ou un exécutable qui n'est pas installé (pas de `uninstall.exe` à côté), ne vérifie jamais rien.

## Préparer le serveur

Un serveur web qui sert des fichiers statiques suffit. Exemple avec un sous-domaine `updates.example.com` :

1. **DNS** : un enregistrement `A` (et `AAAA` si besoin) de `updates.example.com` vers l'adresse du serveur.
2. **Dossier** : `/var/www/nexora-updates/`, lisible par le serveur web, modifiable seulement par le compte qui publie.
3. **HTTPS** : certificat Let's Encrypt (`certbot --nginx -d updates.example.com`), renouvelé automatiquement. HTTP est refusé par l'application.
4. **nginx** :

```nginx
server {
    listen 443 ssl;
    server_name updates.example.com;
    root /var/www/nexora-updates;
    autoindex off;

    # Toujours relu : c'est lui qui annonce la dernière version.
    location ~ ^/(latest|beta|extensions|community)\.json$ {
        add_header Cache-Control "no-cache";
    }
    # Un installateur publié ne change jamais.
    location ~ \.exe$ {
        add_header Cache-Control "public, max-age=31536000, immutable";
    }
}
```

Avec Caddy, le certificat est automatique :

```
updates.example.com {
    root * /var/www/nexora-updates
    file_server
    @manifest path /latest.json /beta.json /extensions.json /community.json
    header @manifest Cache-Control "no-cache"
}
```

Le serveur ne doit pas rediriger : l'application ne suit aucune redirection.

## Créer la clé de signature (une seule fois)

```powershell
cargo xtask keygen --backup D:\coffre\nexora-update-key.txt
```

- La clé privée est rangée dans le coffre de Windows (entrée `NEXORA-release`) et écrite dans le fichier de secours, qui doit être **hors du dépôt** et conservé en lieu sûr (clé USB chiffrée, gestionnaire de mots de passe).
- La clé publique est écrite dans `build/update-key.pub` : la commiter. Chaque build l'embarque.
- **Perdre la clé privée empêche de publier une mise à jour acceptée par les versions installées.** Pour la restaurer sur un autre poste, la remettre dans le coffre de Windows sous la même entrée.
- La clé privée ne va jamais sur le serveur, dans la CI ni dans un commit.

## Configurer le build

Dans le fichier `.env` local (jamais commité) :

```
NEXORA_UPDATE_URL=https://updates.example.com
```

`cargo xtask build`, `package` et `release` lisent cette variable à la compilation.

## Signer l'application (Authenticode)

Sans signature, Windows SmartScreen avertit à l'installation. Pour signer :

1. Obtenir un certificat de signature de code (OV ou EV, sur clé matérielle ou dans un coffre qui l'expose au magasin de certificats de Windows).
2. Mettre son empreinte SHA-1 dans `.env` : `NEXORA_SIGN_THUMBPRINT=…`. L'horodatage vient de `http://timestamp.digicert.com`, ou de `NEXORA_SIGN_TIMESTAMP`.
3. `cargo xtask package`, `release` et `publish` signent alors `nexora.exe`, le désinstallateur et les installateurs, et s'arrêtent si une signature échoue.
4. Vérifier : `signtool verify /pa /all nexora-…-setup.exe`.

La clé privée du certificat ne va jamais dans le dépôt, ni dans `.env`. La réputation SmartScreen se construit avec les téléchargements : l'avertissement peut rester un temps après la première version signée. En cas de détection à tort par Windows Defender, envoyer le fichier à <https://www.microsoft.com/wdsi/filesubmission>.

## Autres paquets

- **Portable** : `cargo xtask package --portable`. L'archive n'est pas envoyée par `publish`. Mettre à jour une copie portable consiste à remplacer `nexora.exe`.
- **winget** : `release` écrit les manifestes dans `target/release/update/winget`. Les vérifier (`winget validate --manifest <dossier>`), les essayer, puis les proposer au dépôt `microsoft/winget-pkgs`. Rien ne les envoie.
- **MSI** : `cargo xtask package --msi`, pour un déploiement en entreprise (`msiexec /i nexora-<version>-x64.msi /qn`). Écrit sans WiX, dont la licence n'est pas acceptée par le projet. Il installe pour tous les comptes et refuse de s'installer si la version de l'installateur `.exe` est présente. NEXORA ne se met pas à jour seul : déployer le paquet suivant le remplace. L'installation pour la machine entière n'a pas été essayée (elle demande des droits d'administrateur) ; `installer-test --msi` vérifie un paquet d'essai installé pour le compte. L'archive n'est pas envoyée par `publish`.
- **Microsoft Store** : `cargo xtask package --msix` ([STORE.md](./STORE.md)). Mis à jour par le Store.
- Sans MSI, l'installateur `.exe` s'utilise aussi en silencieux : `/S`, avec `/D=<dossier>` en dernier.

## Publier une version

1. Vérifier que la section `[Non publié]` de `CHANGELOG.md` décrit tout ce qui change ; `cargo xtask changelog` affiche le brouillon des commits depuis la dernière version pour n'oublier rien.
2. Fixer la version ([ADR-0014](./adr/0014-versions-et-changelog.md) : `X.Y.Z`, ou préversion `-alpha.N`, `-beta.N`, `-rc.N`) :

```powershell
cargo xtask version 1.2.0          # ou 1.2.0-beta.1
git commit -am "chore(release): version 1.2.0"
git tag -a v1.2.0 -m "NEXORA 1.2.0"
```

`cargo xtask version` met la version dans `Cargo.toml` et `Cargo.lock` et date la section du changelog ; il refuse une version qui ne suit pas la version actuelle ou un changelog vide.

3. Écrire les notes de version en Markdown, en anglais et en français.
4. Publier :

```powershell
cargo xtask publish --notes-en notes-en.md --notes-fr notes-fr.md
# préversion (1.2.0-beta.1) :
cargo xtask publish --channel beta --notes-en notes-en.md --notes-fr notes-fr.md
```

`cargo xtask publish` refuse de continuer si le commit courant n'a pas le tag `vX.Y.Z` de la version, puis :

- lance `cargo xtask lint` et les tests (`--skip-checks` pour les sauter quand ils viennent de passer) ;
- construit et signe avec `cargo xtask release` : `target/release/update/` contient les deux installateurs et le manifeste, `latest.json` et `beta.json` pour une version (les testeurs du canal bêta la reçoivent aussi), `beta.json` seul pour une préversion ;
- refuse d'écraser un installateur déjà présent sur le serveur (il est mis en cache pour toujours) ;
- envoie **d'abord les installateurs** par `scp`, vérifie leur taille sur le serveur, **puis le manifeste** (écrit sous un nom temporaire puis renommé), pour qu'un manifeste n'annonce jamais un fichier absent ou incomplet ;
- envoie l'inventaire des composants `nexora-<version>.cdx.json` (CycloneDX) ;
- relit le manifeste à `NEXORA_UPDATE_URL` pour confirmer que la version est annoncée.

La destination vient de `.env`, jamais commité et jamais embarqué dans le build :

```
NEXORA_PUBLISH_TARGET=serveur:/srv/sites/updates.example.com
```

`serveur` est un hôte de `~/.ssh/config` (connexion par clé, sans mot de passe) ; le dossier doit appartenir au compte SSH et être celui que sert le serveur web. Sans `cargo xtask publish`, `cargo xtask release` seul prépare les fichiers à envoyer à la main, dans le même ordre.

5. Vérifier : une copie installée trouve la version avec *Settings › Updates › Vérifier maintenant*.

Garder les anciens installateurs sur le serveur ne gêne pas ; seuls ceux du manifeste courant sont téléchargés.

## Dépannage

| Message | Cause probable |
|---|---|
| Le serveur de mises à jour est injoignable | Serveur arrêté, DNS, certificat expiré, redirection, pare-feu, erreur du serveur (un manifeste absent, `404`, veut dire « rien de publié sur ce canal » et n'est pas une erreur) |
| La mise à jour n'a pas passé les contrôles de sécurité | Manifeste modifié après la signature, mauvaise clé, installateur différent de celui du manifeste (envoi incomplet, fichier remplacé) |
| La mise à jour vers la version X ne s'est pas installée | Installateur interrompu, élévation refusée, antivirus ; la sauvegarde `beforeUpdate` permet de restaurer les données |

Les journaux (`%LOCALAPPDATA%\NEXORA\logs`) indiquent la cause exacte (`update check failed`, `update ready`, `update started`, `updated`).
