# Sécurité — mesures implémentées

Ce document décrit les protections **réellement en place**. La politique de signalement des vulnérabilités est dans [../SECURITY.md](../SECURITY.md) ; les exigences prévues sont dans le README (section 18).

## Surface IPC

Wails n'a pas de système de permissions : toute méthode d'un service lié est appelable par le frontend. Règles :

- seuls les services de `internal/app` sont liés, et `cmd/nexora` lie exactement ceux déclarés dans `app.BoundServiceTypes()` ;
- aucune méthode générique (lecture d'un fichier arbitraire, exécution d'une commande) ;
- chaque méthode valide ses entrées côté Go.

La liste ci-dessous est générée par `task generate` (`go run ./scripts/ipcsurface`) ; la CI échoue si elle n'est pas à jour. Toute ligne ajoutée doit être revue en Pull Request.

<!-- ipc-surface:begin -->
| Service | Méthode | Paramètres | Retour |
|---|---|---|---|
| `AppService` | `Info` | — | `dto.AppInfo` |
<!-- ipc-surface:end -->

## Content Security Policy

Injectée dans les builds de production (`frontend/vite.config.ts`) :

```
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:;
font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none';
frame-ancestors 'none'
```

Elle n'est pas appliquée par le serveur de développement Vite, qui injecte des scripts en ligne.

## Application Windows

- Manifest : `asInvoker` (jamais d'élévation), `longPathAware`, DPI `PerMonitorV2`.
- Instance unique : une seconde instance met la première au premier plan puis se ferme.
- Dossiers de données créés avec des droits réservés à l'utilisateur (`0700`).

## Configuration

- Le fichier `.env` n'est lu que par les builds de développement (tag `dev`). Les builds de release reçoivent leur configuration par `-ldflags -X` : version, commit, identifiant client GitHub (public).
- Aucune variable `VITE_*` ne doit contenir de secret : elles sont intégrées au JavaScript.

## Chaîne d'approvisionnement

- npm : `minimum-release-age=10080` (`frontend/.npmrc`) refuse toute version publiée depuis moins de 7 jours.
- Outils binaires (`sqlc`, `golangci-lint`) : versions épinglées, SHA-256 vérifié avant extraction (`scripts/tools`).
- CI : `gosec` (via golangci-lint), `govulncheck`, `go-licenses`, `pnpm audit`, analyse de secrets `gitleaks`, mises à jour Dependabot.
