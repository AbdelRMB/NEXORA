# Extensions

Une extension déclare ce qu'elle est, ce qu'elle peut faire et ce qu'elle ajoute à l'interface dans un **manifest** JSON. Les modules GitHub, Tâches, Notes, Snippets, Environnements, Statistiques, GitLab et Bitbucket, Docker, Kubernetes et Bases de données sont déclarés de cette façon et se désactivent dans la page *Extensions*. GitLab et Bitbucket, Docker, Kubernetes et Bases de données sont désactivés tant que l'utilisateur ne les active pas (`OPTIONAL` dans `registry.rs`). Projets, Git et Terminaux font partie du cœur de l'application et ne se désactivent pas.

La page *Extensions* montre ce qui est installé et ce qui peut l'être : les modules de l'application et les extensions du catalogue. L'utilisateur peut aussi installer une extension depuis un fichier `.dwx`.

## Manifest

Schéma : [`crates/nexora-plugins/schema/manifest.schema.json`](../crates/nexora-plugins/schema/manifest.schema.json). Un champ inconnu, une permission hors du catalogue ou une valeur hors des règles fait refuser le manifest entier. Taille maximale : 64 Kio.

| Champ | Obligatoire | Contenu |
|---|---|---|
| `id` | oui | Domaine inversé puis un nom : `com.exemple.outil` (minuscules, chiffres, tirets, 100 caractères au plus) |
| `name` · `description` | oui | En anglais, 60 et 200 caractères au plus |
| `version` | oui | Version de l'extension (SemVer) |
| `engine` | oui | Versions de l'API d'extension acceptées, par exemple `^1.0` |
| `author` · `license` | oui | Auteur · identifiant SPDX |
| `permissions` | non | Voir plus bas |
| `contributes` | non | `views`, `commands`, `widgets`, `searchProviders`, `statusBarItems`, `settings` : listes d'identifiants, 100 au plus chacune |
| `titles` | pour une extension installée | Nom de chaque page et commande de `contributes`, et de l'extension elle-même sous son `id` (facultatif) : `{ "<identifiant>": { "en": "…", "fr": "…" } }`, 60 caractères au plus, `fr` facultatif |
| `activationEvents` | non | `onStartup`, `onView:<id>`, `onCommand:<id>`. Lus et vérifiés ; les modules de l'application n'en dépendent pas |

```json
{
  "id": "com.example.hello",
  "name": "Hello",
  "version": "1.0.0",
  "engine": "^1.1",
  "description": "Says hello.",
  "author": "Example",
  "license": "MIT",
  "permissions": ["projects:read"],
  "contributes": { "commands": ["com.example.hello.say"] },
  "titles": { "com.example.hello.say": { "en": "Say hello", "fr": "Dire bonjour" } }
}
```

Règles de plus pour une extension installée :

- `id` ne commence pas par `com.nexora.` ;
- `contributes` : seulement `views` et `commands`, avec des identifiants qui commencent par celui de l'extension, pour qu'elle ne remplace rien de l'application ;
- seulement les permissions qui ont une fonction (tableau suivant).

## Permissions

| Permission | Autorise |
|---|---|
| `projects:read` | Lire la liste des projets |
| `git:read` · `git:write` | Lire · modifier les dépôts |
| `github:read` · `github:write` | Lire · écrire sur GitHub avec le compte de l'utilisateur |
| `terminal:create` | Ouvrir des terminaux |
| `notifications:send` | Envoyer des notifications |
| `network:<domaine>` | Échanger avec ce domaine exact (ni joker, ni adresse IP, ni port) |
| `storage:own` | Garder ses propres données |
| `files:read:project` | Lire les fichiers des projets |

`git:write`, `github:read`, `github:write` et `terminal:create` n'ont pas encore de fonction pour les extensions installées : un fichier qui les demande est refusé.

- Tout est refusé par défaut. Aucune permission ne donne accès à tout.
- Une extension ajoutée par l'utilisateur est désactivée et sans permission jusqu'à son accord explicite sur toutes les permissions demandées. Chaque permission peut ensuite lui être retirée.
- `Registry::check` contrôle qu'une extension est active, qu'elle a demandé la permission et que l'utilisateur l'a accordée. Un refus est journalisé.
- Les modules de l'application sont du code de NEXORA : leurs permissions **décrivent** ce qu'ils font et leur sont données avec l'application. Pour les retirer, il faut désactiver le module.

## Extensions installées

### Le fichier `.dwx`

```text
NXEXT1\n | longueur, manifest | longueur, code WebAssembly | clé publique (32) | signature (64)
```

Les longueurs prennent quatre octets, le moins significatif d'abord. La signature ed25519 couvre tout ce qui la précède. Taille maximale : 8 Mio. La clé prouve que deux versions viennent du même auteur ; elle ne dit pas qui il est. L'application en montre l'empreinte.

- **Installation** : l'application lit et vérifie le fichier, montre la version, l'auteur, la clé et les permissions, puis attend l'accord.
- **Mise à jour** : ouvrir le nouveau fichier. Il doit porter la même clé et une version au moins égale. Les permissions sont montrées à nouveau.
- **Suppression** : efface le fichier, les données, les permissions et le journal de l'extension.

Le fichier est gardé dans la base (`plugin_packages`) et vérifié à chaque démarrage.

### Le catalogue

`extensions.json`, sur le serveur des mises à jour : pour chaque extension, son identifiant, son nom et sa description (anglais, français), sa version, `engine`, son auteur, ses permissions, et le nom, la taille et l'empreinte SHA-256 de son fichier `.dwx`. Le catalogue est signé par la clé des mises à jour (1 Mio au plus) ; une signature, une taille ou une empreinte fausse fait tout refuser. Il est relu au plus toutes les 30 minutes, ou avec le bouton *Actualiser*. Une extension du catalogue passe ensuite par les mêmes contrôles et le même accord qu'un fichier.

`cargo xtask extensions` compile et signe les extensions de `sdk/extensions` ; `--publish` les envoie. Une extension y a un dossier avec `manifest.json`, `listing.json` (description en français) et son code :

| Extension | Rôle | Permissions |
|---|---|---|
| `todos` | Commentaires TODO, FIXME et HACK d'un projet | `projects:read`, `files:read:project` |
| `pending` | Projets avec des changements à commiter, à envoyer ou à récupérer | `projects:read`, `git:read` |
| `toolbox` | JSON, Base64 et URL | aucune |

### Proposer une extension

Avec un compte sur <https://nexora.abdelrahimriche.com/account/>, l'auteur envoie son fichier `.dwx`, une description en français et, s'il le veut, le lien vers le code. L'administrateur l'accepte ou la refuse avec une raison. Le guide public est sur `/developers/`.

Les extensions acceptées sont dans un second catalogue, `community.json`, de même format, signé par une autre clé (`build/extensions-key.pub`) : le serveur le publie seul après chaque décision. L'application lit les deux. Cette clé ne peut pas parler pour NEXORA : une entrée dont l'identifiant commence par `app.nexora.` ou `com.nexora.`, ou qui est déjà dans le catalogue de NEXORA, est ignorée. Si ce catalogue est illisible, celui de NEXORA reste proposé. Une extension ne change jamais de clé d'auteur.

### Les avis

Un compte du site donne de 1 à 5 étoiles à une extension en ligne, une seule fois, et peut changer d'avis ou le retirer ; l'auteur ne note pas la sienne. Les moyennes sont dans `community.json`, sous `ratings` : `{ "<identifiant>": { "tenths": 45, "count": 12 } }` (moyenne en dixièmes d'étoile, nombre de comptes), pour les extensions de NEXORA aussi. La page *Extensions* les montre dans le détail. Une valeur hors des règles est ignorée ; une version précédente de NEXORA ignore ce champ. L'application n'envoie rien : les installations ne sont pas comptées.

### Exécution

Le code s'exécute dans un interpréteur WebAssembly (`wasmi`), dans le processus de NEXORA mais sans accès au système : il ne voit que sa mémoire et quatre fonctions. Chaque événement part d'une instance neuve ; ce qui doit durer va dans `storage`.

| Limite | Valeur |
|---|---|
| Mémoire | 64 Mio |
| Calcul par événement | 10⁹ unités, une seconde environ |
| Appels par événement | 200, refusés après 30 s |
| Message | 2 Mio |
| Données gardées | 5 Mio, 1 000 clés |
| Notifications par événement | 3 |

Une extension qui dépasse une limite, s'arrête sur une erreur ou répond autre chose que ce qui est décrit ici est désactivée. Un appel refusé reçoit une erreur et ne la désactive pas.

### Interface binaire

Le module exporte sa mémoire (`memory`) et `nexora_run(length: i32)`. Il ne peut importer que ces fonctions du module `nexora` :

| Fonction | Rôle |
|---|---|
| `read(at)` | Copie le message en attente à l'adresse `at` : l'événement (`length` octets), puis la réponse au dernier appel |
| `call(at, length) -> length` | Envoie une demande ; donne la longueur de sa réponse, à lire avec `read` |
| `answer(at, length)` | Répond à l'événement |
| `log(at, length)` | Écrit une ligne dans le journal de l'application (500 caractères) |

Une fonction `start` ou un autre import font refuser le fichier.

### Messages

Un événement, en JSON : `{ "api": "1.1.0", "language": "fr", "event": … }`, où `event` est l'un de :

- `{ "type": "view", "id": "…" }` : une page est ouverte ;
- `{ "type": "command", "id": "…" }` : une commande est lancée ;
- `{ "type": "action", "view": "…", "id": "…", "values": { "<champ>": "…" } }` : un bouton est utilisé.

La réponse : `{ "message": "…", "screen": { "blocks": [ … ] } }`, les deux facultatifs. Sans `screen`, la page affichée reste.

| Bloc | Champs |
|---|---|
| `heading` | `text` |
| `text` | `text`, `muted` |
| `code` | `text` |
| `list` | `items` |
| `table` | `columns`, `rows` (autant de cellules que de colonnes) |
| `input` | `id`, `label`, `value` |
| `button` | `id`, `label` |

300 blocs, 1 000 lignes et 20 colonnes au plus. NEXORA dessine la page, toujours sous le nom de l'extension ; aucun lien, image ou code de l'extension n'entre dans l'interface.

Une demande : `{ "call": "…", … }`. La réponse : `{ "ok": … }` ou `{ "error": "<code>" }`.

| Demande | Champs | Permission | Réponse |
|---|---|---|---|
| `projects.list` | | `projects:read` | `[{ "id", "name" }]`, sans les chemins |
| `git.status` | `project` | `git:read` | `branch`, `staged`, `unstaged`, `untracked`, `conflicts`, `ahead`, `behind` |
| `files.list` | `project` | `files:read:project` | Chemins des fichiers que Git n'ignore pas |
| `files.read` | `project`, `path` | `files:read:project` | Texte d'un fichier de cette liste |
| `notifications.send` | `text` (200 caractères) | `notifications:send` | `null` |
| `storage.keys` | | `storage:own` | Noms gardés |
| `storage.get` | `key` | `storage:own` | Texte ou `null` |
| `storage.set` | `key`, `value` (absent : oublier) | `storage:own` | `null` |
| `http.send` | `method`, `url`, `headers`, `body` | `network:<domaine>` | `status`, `headers`, `body` |

- Les fichiers dont le nom annonce un secret (`.env`, clés, certificats, `credentials`…) ne sont ni listés ni lus.
- `http.send` : HTTPS, port par défaut, domaine exact, 15 s. Une redirection n'est pas suivie.

### Écrire une extension en Rust

`sdk/nexora-extension` cache l'interface binaire, `sdk/hello` est un exemple complet (page, champ, bouton, tableau, commande, notification, données gardées). Depuis la racine du dépôt :

```powershell
cargo build --manifest-path sdk/Cargo.toml --release --target wasm32-unknown-unknown
cargo run -p nexora-plugins --example dwx -- keygen C:\cle\auteur.key
cargo run -p nexora-plugins --example dwx -- pack sdk/hello/manifest.json sdk/target/wasm32-unknown-unknown/release/hello.wasm C:\cle\auteur.key hello.dwx
cargo run -p nexora-plugins --example dwx -- check hello.dwx
```

La clé d'auteur est un secret : la garder hors du dépôt, avec une copie. Sans elle, aucune mise à jour n'est possible. `pack` applique les mêmes contrôles que l'installation.

Le SDK est sous la licence du projet. L'interface binaire décrite ici suffit pour écrire une extension sans lui, dans tout langage qui se compile en WebAssembly.

## Cycle de vie

| État | Sens |
|---|---|
| Active | Ses contributions sont dans l'interface, son travail de fond s'exécute |
| Désactivée | Ses contributions disparaissent, ses données restent |
| Non compatible | `engine` n'accepte pas la version de l'API : elle ne peut pas être activée |
| Arrêtée après une erreur | Un défaut de son travail l'a désactivée. L'application et les autres extensions continuent. Elle se réactive à la main |

L'état, les permissions accordées et les 50 derniers événements de chaque extension sont dans la base (`plugin_configurations`, `plugin_events`). Activer ou désactiver s'applique aussitôt, sans redémarrage. Une erreur renvoyée par le travail de fond, par exemple un réseau absent, ne désactive pas une extension.

## Versions de l'API

L'API d'extension a sa propre version SemVer (`API_VERSION`, actuellement **1.1.0**), indépendante de celle de NEXORA :

- **correctif** : aucun changement pour les extensions ;
- **mineure** : ajout d'une permission, d'un point de contribution ou d'un champ facultatif ;
- **majeure** : retrait ou changement de sens. Les extensions qui déclarent `^1` deviennent non compatibles.

Un élément à retirer est d'abord déprécié dans une version mineure, signalé ici et dans le `CHANGELOG.md`, puis gardé au moins deux versions mineures de NEXORA avant la version majeure de l'API qui le retire.

## Ajouter un module interne

1. Écrire `crates/nexora-plugins/internal/<module>.json` et l'ajouter à `internal()`.
2. Utiliser les identifiants réels des pages, commandes, widgets et sections : le test `the_manifests_name_what_exists` les vérifie.
3. Passer le travail de fond par `Extensions::run`.
