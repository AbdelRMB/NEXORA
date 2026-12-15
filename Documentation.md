# Documentation — Dev Workspace

> **Version documentée** : `0.0.0` (pré-développement)
> **Dernière mise à jour** : 2026-12-15

Ce fichier décrit **ce qui existe réellement** dans le projet. Il est mis à jour à chaque changement de comportement, d'architecture, de commande, de configuration, de schéma de base, d'API interne ou de procédure.

- Vision et fonctionnalités prévues : [README.md](./README.md)
- Licence : [LICENSE](./LICENSE)

---

## Sommaire

1. [État du projet](#1-état-du-projet)
2. [Structure du dépôt](#2-structure-du-dépôt)
3. [Architecture](#3-architecture)
4. [Installation et commandes](#4-installation-et-commandes)
5. [Configuration](#5-configuration)
6. [Base de données](#6-base-de-données)
7. [API interne (services liés et événements)](#7-api-interne-services-liés-et-événements)
8. [Sécurité](#8-sécurité)
9. [Tests](#9-tests)
10. [Conventions](#10-conventions)
11. [Licence](#11-licence)
12. [Historique de la documentation](#12-historique-de-la-documentation)

---

## 1. État du projet

Le projet est en **phase de conception**. Aucun code applicatif n'existe.

| Élément | État |
|---|---|
| Code backend (Go) | Non commencé |
| Code frontend (React) | Non commencé |
| Base de données | Non commencée |
| CI | Non configurée |
| Documentation de conception | `README.md` |
| Licence | `LICENSE` : PolyForm Strict 1.0.0 ; autorisation de contribution dans `CONTRIBUTING.md` |
| Langue de l'application | Anglais par défaut, traduction française (prévu, aucun code) |

## 2. Structure du dépôt

Fichiers versionnés actuellement présents :

```
.
├── .gitignore         # Exclut les fichiers locaux (dont ROADMAP.md) et les secrets
├── CONTRIBUTING.md    # Processus de contribution et autorisation de modifier pour une PR
├── Documentation.md   # Ce fichier
├── LICENSE            # PolyForm Strict License 1.0.0
└── README.md          # Présentation, vision, architecture cible
```

La structure cible complète est décrite dans le README (section 10). Elle sera reportée ici au fur et à mesure de sa création.

## 3. Architecture

Aucune architecture implémentée. Architecture cible : Go + Wails (backend et application desktop), React + TypeScript (interface), SQLite avec migrations goose (données). Voir le README, section 8.

## 4. Installation et commandes

Aucune commande disponible pour l'instant.

## 5. Configuration

Aucune configuration disponible pour l'instant.

## 6. Base de données

Aucun schéma ni migration pour l'instant.

## 7. API interne (services liés et événements)

Aucun service lié Wails ni événement pour l'instant.

## 8. Sécurité

Aucun code exécuté pour l'instant. Les exigences de sécurité prévues sont décrites dans le README, section 18.

## 9. Tests

Aucun test pour l'instant.

## 10. Conventions

- Commits : [Conventional Commits 1.0.0](https://www.conventionalcommits.org/fr/v1.0.0/), format `<type>(<portée>): <description>`, en français, à l'impératif.
- Branches : `feat/…`, `fix/…`, `docs/…`, `refactor/…`, `chore/…`, `security/…`.
- Toute modification de comportement met à jour ce fichier dans le même commit.
- Langue de l'application : anglais (langue source), traduite en français. Aucun texte d'interface en dur ; toute nouvelle clé de traduction est ajoutée en anglais et en français dans le même commit.
- Code, identifiants, commentaires de code et logs : en anglais.

## 11. Licence

Le projet est distribué sous la **PolyForm Strict License 1.0.0** (texte officiel non modifié dans [LICENSE](./LICENSE), source : <https://polyformproject.org/licenses/strict/1.0.0>) :

- utilisation autorisée à des fins non commerciales ;
- consultation du code source autorisée ;
- modification, travaux dérivés et distribution interdits ;
- usage commercial soumis à une licence écrite du titulaire.

[CONTRIBUTING.md](./CONTRIBUTING.md) accorde une autorisation supplémentaire : forker et modifier le logiciel **uniquement** pour proposer une Pull Request au dépôt officiel. Le contributeur accorde au titulaire une licence sur sa contribution.

Ce n'est pas une licence open source au sens de l'OSI.

## 12. Historique de la documentation

| Date | Version | Changement |
|---|---|---|
| 2026-12-15 | 0.0.0 | Création du fichier ; ajout de la licence et du `.gitignore` |
| 2026-12-15 | 0.0.0 | Licence remplacée par PolyForm Strict 1.0.0 ; ajout de `CONTRIBUTING.md` ; anglais défini comme langue de l'application, avec traduction française |
