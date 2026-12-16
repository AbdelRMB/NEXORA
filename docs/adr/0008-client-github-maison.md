# ADR-0008 : Client GitHub et modèles écrits dans le projet

- **Statut** : Accepté (reconduit dans la version Rust, [ADR-0011](./0011-migration-rust-skia.md))
- **Date** : 2026-12-16
- **Tâche** : GITHUB-020

## Contexte

NEXORA appelle l'API REST de GitHub : dépôts, branches, comparaisons, comptes, créations et forks. Le client doit :

- mettre les réponses en cache avec leur ETag (une réponse 304 ne consomme pas de quota) ;
- respecter les limites primaires et secondaires ;
- servir la copie en cache hors ligne ;
- convertir chaque échec en code d'erreur stable ;
- ne jamais laisser le jeton sortir de l'en-tête `Authorization`.

## Options envisagées

1. **`google/go-github`** : couvre toute l'API, modèles complets. Mais c'est une dépendance volumineuse (plusieurs centaines de types), avec son propre transport : le cache persistant, la file à priorités et la conversion des erreurs se greffent mal autour. Sa licence (BSD-3-Clause) serait acceptable.
2. **Client et modèles maison** : `net/http`, quelques modèles limités aux champs utilisés. Cache, limites, file et erreurs sont écrits une seule fois, au même endroit. Il faut ajouter les modèles au fil des fonctionnalités.

## Décision

NEXORA utilise un client écrit dans le projet (`internal/github`), avec des modèles réduits aux champs affichés.

Le comportement attendu (cache conditionnel, priorités, hors ligne, codes d'erreur, jeton isolé) est au cœur du client et se teste avec un serveur local. Une bibliothèque générique n'en apporterait aucune partie.

## Conséquences

- Aucune dépendance ajoutée ; chaque appel passe par le même chemin, testé (`httptest`).
- Chaque nouvelle ressource demande son modèle et ses tests.
- À revoir si la Bêta (Pull Requests, Actions, revues) rend les modèles trop nombreux : `go-github` pourrait alors fournir les types seuls, sous le même transport.
