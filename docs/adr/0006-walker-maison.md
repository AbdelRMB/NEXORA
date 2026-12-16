# ADR-0006 : Parcours des disques écrit dans le projet

- **Statut** : Accepté (reconduit dans la version Rust, [ADR-0011](./0011-migration-rust-skia.md))
- **Date** : 2026-12-15
- **Tâche** : DISC-030

## Contexte

La découverte des projets parcourt tous les disques de l'ordinateur. Le parcours doit :

- élaguer tôt (dossiers système, caches, dépendances) sans lire leur contenu ;
- ne jamais ouvrir un fichier OneDrive à la demande (ce qui le téléchargerait) ;
- s'arrêter à un dépôt Git sans le parcourir ;
- tourner à priorité basse, avec pause, reprise et annulation ;
- adapter la concurrence au disque (SSD ou disque dur).

Les bibliothèques de parcours parallèle (`fastwalk`, `godirwalk`…) n'exposent pas assez de contrôle sur l'élagage par dossier, la pause et les attributs Windows, et ajouteraient une dépendance.

## Décision

Le parcours est écrit dans `internal/discovery/walker.go`, sur `os.ReadDir` :

- une pile partagée (parcours en profondeur) et N travailleurs par volume ;
- les attributs Windows viennent de la liste du dossier (`Win32FileAttributeData`), sans appel système supplémentaire ;
- les liens et jonctions sont ignorés par défaut ; s'ils sont suivis, l'identifiant unique de fichier évite les boucles.

## Conséquences

- Aucune dépendance ajoutée ; le comportement est testé sur des arborescences synthétiques.
- Le code du parcours est à maintenir dans le projet.
- Un parcours accéléré par la MFT NTFS reste possible plus tard (tâche FUT-004) sans changer l'interface du service.
