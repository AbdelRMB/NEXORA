# ADR-0018 : Éditeur de code intégré

- **Statut** : Accepté
- **Date** : 2026-12-21
- **Tâche** : EDIT-001, EDIT-002

## Contexte

L'onglet *Fichiers* montre le contenu d'un projet en lecture seule. Pour une retouche (une configuration, un README, une ligne de code), il faut ouvrir un autre éditeur. La Phase 24 ajoute un éditeur intégré avant la version 1.0.

Contraintes :

- L'interface est en GPUI (ADR-0012) : pas de composant d'éditeur prêt à l'emploi. Celui de Zed est sous GPL, une licence refusée par le projet.
- Un fichier s'ouvre en entier en mémoire jusqu'à 20 Mo. Au-delà, il reste en lecture seule ; au-delà de 200 Mo, il ne s'ouvre pas.
- La frappe ne doit jamais attendre la coloration ni la relecture du disque.
- Le texte écrit sur le disque doit rester tel qu'il était hors des modifications : encodage, BOM et fins de ligne.
- Peu de dépendances nouvelles, toutes sous une licence acceptée.

## Options envisagées

1. **Tampon en corde (`ropey`), coloration `tree-sitter`, client LSP** : le plan de départ de la Phase 24. Une corde rend les insertions en O(log n) sur des fichiers énormes. `tree-sitter` demande une grammaire compilée par langage, soit du code C et une chaîne de build plus lourde.
2. **Vecteur de lignes, coloration `syntect` ligne par ligne** : une insertion copie au plus la ligne touchée, plus un décalage du vecteur quand des lignes sont ajoutées ou retirées. C'est assez rapide jusqu'à 20 Mo. `syntect` est déjà utilisé pour l'aperçu du code, et son état d'analyse peut être gardé à chaque ligne.
3. **Champ de texte multi-ligne existant (`TextInput`)** : il garde le texte en une seule chaîne et dessine tous ses paragraphes. Il ne tient pas un fichier de plusieurs milliers de lignes.

## Décision

Option 2.

- **Crate `nexora-editor`**, sans interface et sans autre crate NEXORA. Il dépend seulement de `regex`.
  - `buffer` : lignes séparées par `\n`. Un fichier tout en CRLF est gardé sans `\r` et réécrit en CRLF ; un fichier aux fins mélangées garde ses `\r` dans le texte, donc ses octets.
  - Les modifications forment des lots (`Edit`) appliqués d'un coup. Ils rendent les modifications qui les annulent, et `Mapping` fait suivre une position à travers eux.
  - `document` : curseurs multiples et commandes d'édition. L'historique est groupé par mot tapé, par suite d'effacements ou par commande.
  - `search` : recherche et remplacement (casse, mot entier, expression régulière, groupes `$1`).
  - `config` : lecture de `.editorconfig`.
  - Des tests de propriétés vérifient que tout annuler rend le texte d'origine.
- **Écriture des fichiers dans `nexora-files`** : le texte est écrit dans un fichier temporaire du même dossier, puis renommé à la place de l'original.
  - Le chemin passe par `Root` (`pathguard`).
  - Si la taille ou la date du fichier ont changé depuis sa lecture, l'écriture est refusée (`CONFLICT`).
  - Un caractère que Windows-1252 ne peut pas écrire est refusé.
- **Vue `nexora-widgets::editor`** : seules les lignes visibles sont mises en forme. La coloration `syntect` avance jusqu'à la dernière ligne affichée, 2 000 lignes par image au plus, et repart de la première ligne modifiée.
  - La saisie passe par `EntityInputHandler` (IME) sur la ligne du curseur principal.
  - La marge Git vient d'un diff `imara-diff`, déjà utilisé par l'application, calculé hors du thread de l'interface.
- `tree-sitter`, le client LSP, les onglets de fichiers et le repliement restent prévus dans la feuille de route ; ils pourront remplacer ou compléter ces choix.

## Conséquences

- Aucune dépendance nouvelle pour l'éditeur : `regex`, `syntect` et `imara-diff` étaient déjà dans le projet.
- Une ligne de plusieurs mégaoctets (fichier minifié) reste lente à modifier. Elle est dessinée jusqu'à 10 000 octets et n'est pas colorée au-delà de 4 Ko.
- La coloration de `syntect` se fait par expressions régulières : moins précise que `tree-sitter`, sans structure (plan, repliement).
- Le passage à une corde ne toucherait que le module `buffer`, dont l'interface (`line`, `apply`, positions ligne et octet) cache le stockage.
