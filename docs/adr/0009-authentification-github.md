# ADR-0009 : Authentification GitHub

- **Statut** : Accepté (reconduit dans la version Rust, [ADR-0011](./0011-migration-rust-skia.md))
- **Date** : 2026-12-16
- **Tâche** : GITHUB-030, GITHUB-170

## Contexte

NEXORA est une application de bureau distribuée : elle ne peut garder aucun secret client. Elle doit accéder aux dépôts privés, aux organisations et aux adresses e-mail du compte, et plus tard aux workflows, aux gists et aux notifications.

## Options envisagées

1. **OAuth App, Device Flow** : aucun secret client ; l'utilisateur saisit un code sur github.com. Les scopes sont larges (`repo`), et une organisation peut restreindre les OAuth Apps (accès refusé tant qu'elle ne l'approuve pas). Le jeton n'expire pas.
2. **GitHub App** : permissions fines, jetons expirants. Mais l'application doit être installée sur chaque compte ou organisation, et le rafraîchissement des jetons d'utilisateur demande un secret client ou un service intermédiaire.
3. **Personal Access Token** saisi par l'utilisateur : aucune inscription d'application ; les jetons *fine-grained* limitent l'accès à certains dépôts.

## Décision

L'OAuth App en Device Flow est la méthode principale, et le Personal Access Token l'alternative, toujours disponible.

- **Scopes de base**, demandés à la connexion : `repo`, `read:org`, `user:email`.
- **Autorisations progressives** : les autres scopes (`workflow`, `delete_repo`, `gist`, `notifications`, `admin:public_key`, `admin:repo_hook`, `project`, `write:discussion`, `admin:org`) ne sont demandés qu'au premier usage d'une fonctionnalité qui en a besoin, par un nouveau Device Flow qui les ajoute aux scopes de base.
- **Identifiant client** : il est injecté à la construction (`NEXORA_GITHUB_CLIENT_ID`). Sans lui, seul le jeton personnel est proposé (`GITHUB_DEVICE_FLOW_UNAVAILABLE`).
- **Stockage** : le jeton va uniquement dans le coffre système (`github:<id du compte>`). La base ne garde que le compte (login, nom, avatar, scopes, méthode). Le jeton ne passe jamais par l'interface, les logs ni les événements.
- **Déconnexion** : elle supprime le jeton, le compte et le cache. La révocation se fait sur github.com : une application sans secret client ne peut pas révoquer son jeton OAuth.

## Conséquences

- La connexion fonctionne sans aucun service tiers.
- Une organisation qui restreint les OAuth Apps rend ses dépôts inaccessibles (`GITHUB_ORG_RESTRICTED`) jusqu'à son approbation ; le jeton personnel contourne la restriction si elle l'autorise.
- À revoir si GitHub déprécie les OAuth Apps ou si plusieurs comptes deviennent nécessaires (GITHUB-037).
