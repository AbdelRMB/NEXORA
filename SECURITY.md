# Politique de sécurité

## Signaler une vulnérabilité

**N'ouvrez pas d'issue publique** pour une vulnérabilité.

Utilisez la fonction [*Report a vulnerability*](https://github.com/AbdelRMB/NEXORA/security/advisories/new) de GitHub (onglet *Security* du dépôt). Indiquez :

- la version ou le commit concerné ;
- les étapes pour reproduire le problème ;
- l'impact estimé.

Vous recevrez un accusé de réception sous 7 jours. Merci de ne pas divulguer la vulnérabilité avant la publication d'un correctif.

## Versions prises en charge

Le projet est en développement : seule la branche `main` reçoit des correctifs. Une politique de support par version sera publiée avec la version 1.0.

NEXORA est en cours de migration vers Rust ([ADR-0011](./docs/adr/0011-migration-rust-skia.md)) : jusqu'à la bascule, la version Go reste la version distribuée et reçoit les correctifs de sécurité.

## Mesures en place

Les mesures de sécurité réellement implémentées sont décrites dans [docs/SECURITY.md](./docs/SECURITY.md).
