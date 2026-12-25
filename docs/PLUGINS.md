# Extensions

Une extension déclare ce qu'elle est, ce qu'elle peut faire et ce qu'elle ajoute à l'interface dans un **manifest** JSON. Les modules GitHub, Tâches, Notes, Snippets, Environnements, Statistiques, Docker et Bases de données sont déclarés de cette façon et se désactivent dans la page *Extensions*. Docker et Bases de données sont désactivés tant que l'utilisateur ne les active pas (`OPTIONAL` dans `registry.rs`). Projets, Git et Terminaux font partie du cœur de l'application et ne se désactivent pas.

**Aucun code tiers n'est exécuté** : il n'est pas possible d'installer une extension.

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
| `activationEvents` | non | `onStartup`, `onView:<id>`, `onCommand:<id>`. Lus et vérifiés ; les modules de l'application n'en dépendent pas |

```json
{
  "id": "com.example.hello",
  "name": "Hello",
  "version": "1.0.0",
  "engine": "^1.0",
  "description": "Says hello.",
  "author": "Example",
  "license": "MIT",
  "permissions": ["projects:read"],
  "contributes": { "commands": ["hello.say"] },
  "activationEvents": ["onCommand:hello.say"]
}
```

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

- Tout est refusé par défaut. Aucune permission ne donne accès à tout.
- Une extension ajoutée par l'utilisateur est désactivée et sans permission jusqu'à son accord explicite sur toutes les permissions demandées. Chaque permission peut ensuite lui être retirée.
- `Registry::check` contrôle qu'une extension est active, qu'elle a demandé la permission et que l'utilisateur l'a accordée. Un refus est journalisé.
- Les modules de l'application sont du code de NEXORA : leurs permissions **décrivent** ce qu'ils font et leur sont données avec l'application. Pour les retirer, il faut désactiver le module.

## Cycle de vie

| État | Sens |
|---|---|
| Active | Ses contributions sont dans l'interface, son travail de fond s'exécute |
| Désactivée | Ses contributions disparaissent, ses données restent |
| Non compatible | `engine` n'accepte pas la version de l'API : elle ne peut pas être activée |
| Arrêtée après une erreur | Un défaut (panic) de son travail de fond l'a désactivée. L'application et les autres extensions continuent. Elle se réactive à la main |

L'état, les permissions accordées et les 50 derniers événements de chaque extension sont dans la base (`plugin_configurations`, `plugin_events`). Activer ou désactiver s'applique aussitôt, sans redémarrage. Une erreur renvoyée par le travail de fond, par exemple un réseau absent, ne désactive pas une extension.

## Versions de l'API

L'API d'extension a sa propre version SemVer (`API_VERSION`, actuellement **1.0.0**), indépendante de celle de NEXORA :

- **correctif** : aucun changement pour les extensions ;
- **mineure** : ajout d'une permission, d'un point de contribution ou d'un champ facultatif ;
- **majeure** : retrait ou changement de sens. Les extensions qui déclarent `^1` deviennent non compatibles.

Un élément à retirer est d'abord déprécié dans une version mineure, signalé ici et dans le `CHANGELOG.md`, puis gardé au moins deux versions mineures de NEXORA avant la version majeure de l'API qui le retire.

## Ajouter un module interne

1. Écrire `crates/nexora-plugins/internal/<module>.json` et l'ajouter à `internal()`.
2. Utiliser les identifiants réels des pages, commandes, widgets et sections : le test `the_manifests_name_what_exists` les vérifie.
3. Passer le travail de fond par `Extensions::run`.
