# ADR-0001 : Enregistrer les décisions d'architecture

- **Statut** : Accepté
- **Date** : 2026-12-15
- **Tâche** : FOUND-003

## Contexte

Le projet repose sur plusieurs choix structurants (framework desktop, pilote SQLite, organisation des paquets, sécurité de l'IPC). Sans trace écrite, les raisons de ces choix se perdent et les décisions sont rediscutées.

## Décision

Chaque décision d'architecture est consignée dans un ADR (*Architecture Decision Record*) au format de [`0000-template.md`](./0000-template.md), dans `docs/adr/`, numéroté sur quatre chiffres et rédigé en français.

Un ADR accepté n'est pas modifié sur le fond. Une décision qui change fait l'objet d'un nouvel ADR, et l'ancien passe au statut « Remplacé par ADR-YYYY ».

## Conséquences

- Les choix et leurs raisons restent consultables dans le dépôt, à côté du code.
- Toute Pull Request qui introduit un choix structurant ajoute un ADR.
