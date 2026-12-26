# Microsoft Store

Le Microsoft Store distribue NEXORA dans un paquet MSIX que Microsoft signe : pas de certificat à acheter, pas d'avertissement SmartScreen. Le paquet se construit déjà ; **rien n'est encore publié**.

## Ce qui change dans cette copie

| Sujet | Copie du Store |
|---|---|
| Mises à jour | Par le Store ; NEXORA ne cherche rien et *Settings › Updates* le dit |
| Données | Dossier du paquet (`%LOCALAPPDATA%\Packages\<paquet>\LocalState`), retiré par Windows à la désinstallation. Séparées de celles de NEXORA installé par son installateur : les deux copies peuvent être ouvertes ensemble |
| Connexions | Coffre de Windows, entrées `NEXORA-store:*`. Windows ne les retire pas à la désinstallation : *Settings › Privacy* les efface avant |
| Démarrage avec Windows | Tâche `NexoraStartup` déclarée par le paquet. Si l'utilisateur la désactive dans les réglages de Windows, lui seul peut la remettre |
| Notifications | Au nom du paquet |
| Liens `nexora://` | Déclarés par le paquet |

Les programmes lancés par NEXORA (Git, terminaux, serveurs de langage) tournent hors du paquet, d'après la [documentation de Windows](https://learn.microsoft.com/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute) : leurs fichiers vont aux endroits habituels. Le paquet ne demande que `runFullTrust`.

## Construire le paquet

Il faut le SDK de Windows (`makeappx.exe`, `makepri.exe`).

1. Dans Partner Center, créer un compte (la vérification d’un compte d’entreprise prend plusieurs semaines), réserver le nom, puis ouvrir *Identité du produit*.
2. Recopier les trois valeurs dans `.env` : `NEXORA_STORE_NAME` (*Package/Identity/Name*), `NEXORA_STORE_PUBLISHER` (*Package/Identity/Publisher*, `CN=…`) et `NEXORA_STORE_PUBLISHER_NAME` (*PublisherDisplayName*).
3. `cargo xtask package --msix` écrit `target/release/nexora-<version>-x64.msix`, et les mêmes fichiers dans `target/release/msix`.

Sans ces valeurs, le paquet a une identité d'essai, que le Store refuse.

Le Store veut quatre nombres, le premier jamais nul et le dernier toujours nul. `X.Y.Z-alpha.N` devient `X+1.Y.(Z×1000+N).0` ; une bêta ajoute 300 à `N`, une RC 600, et une version finale compte pour 999. Ainsi `0.1.0-alpha.22` donne `1.1.22.0`.

## Essayer avant d'envoyer

Windows n'installe pas un paquet non signé, sauf décompressé et en **mode développeur** (*Paramètres › Système › Options avancées*, ou *Espace développeurs* sur les versions plus anciennes) :

```powershell
Add-AppxPackage -Register target\release\msix\AppxManifest.xml
Get-AppxPackage NEXORA.Test | Remove-AppxPackage   # le retire, avec ses données
```

À vérifier, car aucun test automatique ne le fait :

- [ ] NEXORA s'ouvre, garde ses données après un redémarrage, et à côté de NEXORA installé.
- [ ] *Settings › Updates* dit que le Store s'en charge.
- [ ] Dans un terminal, `echo test > $env:APPDATA\nexora-essai.txt` crée un fichier visible par l'Explorateur dans `%APPDATA%` (programmes lancés hors du paquet).
- [ ] Git : commit et *push* avec la connexion habituelle.
- [ ] Une notification de Windows s'affiche, et un clic ouvre la bonne page.
- [ ] *Démarrer avec Windows* ajoute NEXORA aux applications de démarrage, puis l'enlève.
- [ ] Un lien `nexora://settings/general` ouvre la page.
- [ ] Icônes nettes dans le menu Démarrer et la barre des tâches, en clair et en sombre.
- [ ] La désinstallation enlève le dossier du paquet.

## Envoyer

Le Store demande aussi :

- une **politique de confidentialité** à une adresse publique (règle 10.5.1, obligatoire pour une application de bureau) ; le site n'en a pas encore ;
- au moins une capture d'écran (`cargo xtask screenshots`) ;
- la classification par âge, un questionnaire de Partner Center ;
- la raison de `runFullTrust`, et des notes pour la certification.

### Raison de `runFullTrust`

> NEXORA is a desktop application for developers. It finds the projects on the disks of the user, runs their own Git, shells and development tools, and edits their files. These need the rights of a normal desktop application. It never asks for administrator rights.

### Notes pour la certification

> No account is needed. Git for Windows is needed for the Git pages. GitHub is optional. Extensions are optional: they come from a signed catalogue, install only after the user accepts the permissions they list, and run in a WebAssembly sandbox without access to the system.

### Fiche en anglais

**Short description** — Your projects, Git, terminals, tasks and notes in one window.

**Description**

> The Git pages need Git for Windows, installed separately.
>
> NEXORA finds the projects on your computer and puts what you use every day around them.
>
> • Projects: found by themselves, with their branch and their state
> • Git: changes, commits, branches, history, conflicts, push and pull
> • GitHub: pull requests, issues, workflows and notifications
> • Terminals: PowerShell, Command Prompt, Git Bash and WSL, in tabs and splits
> • Editor: colours, search, and the language servers you have
> • Tasks, notes and snippets, linked to your projects
> • Extensions: add only what you need
>
> Your data stays on your computer. There is no NEXORA account to create and no telemetry. In English and French.

**Search terms** — git client, developer tools, terminal, code editor, project manager, notes, tasks

### Fiche en français

**Description courte** — Vos projets, Git, vos terminaux, vos tâches et vos notes dans une seule fenêtre.

**Description**

> Les pages Git demandent Git for Windows, à installer séparément.
>
> NEXORA trouve les projets de votre ordinateur et réunit autour d'eux ce que vous utilisez chaque jour.
>
> • Projets : trouvés tout seuls, avec leur branche et leur état
> • Git : changements, commits, branches, historique, conflits, push et pull
> • GitHub : pull requests, issues, workflows et notifications
> • Terminaux : PowerShell, invite de commandes, Git Bash et WSL, en onglets et côte à côte
> • Éditeur : couleurs, recherche, et les serveurs de langage que vous avez
> • Tâches, notes et snippets, liés à vos projets
> • Extensions : n'ajoutez que ce dont vous avez besoin
>
> Vos données restent sur votre ordinateur. Aucun compte NEXORA à créer, aucune télémétrie. En anglais et en français.

**Mots-clés** — client git, outils développeur, terminal, éditeur de code, gestion de projets, notes, tâches

## Règles du Store à respecter

Relues le 2026-12-26 dans les [règles 7.20](https://learn.microsoft.com/windows/apps/publish/store-policies) :

- **10.2.2 et 10.2.3** : ce qui se télécharge doit rester dans ce que la fiche décrit et améliorer le produit. Les extensions sont donc nommées dans la description.
- **10.2.4** : une dépendance à un autre logiciel se dit au début de la description (Git).
- **10.2.8** : rien ne change dans Windows sans accord ; le démarrage avec Windows est désactivé au départ.
- **10.6** : ne déclarer que les autorisations utiles.
