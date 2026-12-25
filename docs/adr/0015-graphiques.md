# ADR-0015 : Graphiques dessinés avec GPUI

- **Statut** : Accepté
- **Date** : 2026-12-25
- **Tâche** : STATS-001

## Contexte

La page *Statistiques* et trois widgets du tableau de bord montrent des nombres par jour, par semaine ou par projet. Il faut des graphiques lisibles dans les deux thèmes, utilisables au clavier et par un lecteur d'écran, sans ralentir la page.

## Options envisagées

1. **Bibliothèque de graphiques** (`plotters` et équivalents) : elle produit une image ou dessine sur sa propre surface. Le texte, le thème, le survol et l'accessibilité de GPUI seraient à refaire autour.
2. **Tracés sur le `canvas` de GPUI** : liberté totale pour les courbes. Le survol et les noms accessibles sont à calculer à la main pour chaque barre.
3. **Éléments GPUI** : une barre est un élément avec sa hauteur. La mise en page, le survol et le thème sont ceux du reste de l'interface.

## Décision

- Les barres, le calendrier d'activité et les classements sont des **éléments GPUI** (`nexora-widgets::chart` : `BarChart`, `DayGrid`, `RankedBars`).
- Le `canvas` reste réservé aux courbes (`nexora_ui::paint::sparkline`) et au graphe des commits, qu'aucun élément ne sait dessiner.
- Aucune dépendance n'est ajoutée.

### Règles

- **Une seule série et une seule couleur** par graphique : la couleur d'accent. Le calendrier en utilise cinq nuances, du neutre à l'accent, avec une légende.
- **Aucune valeur n'est donnée par la couleur seule** : la barre survolée, ou atteinte avec les flèches, est écrite au-dessus du graphique.
- **Clavier** : un graphique prend le focus ; les flèches, Début et Fin parcourent ses valeurs, Échap revient au total. La valeur est annoncée aux lecteurs d'écran.
- **Taille** : 372 éléments au plus pour un graphique (un an de jours). Les longues périodes sont regroupées par semaine avant d'être dessinées.
- L'export CSV donne les mêmes nombres sous forme de tableau.

## Conséquences

- Les graphiques suivent le thème, l'accent, l'échelle et la langue sans code particulier.
- Une série de plusieurs milliers de points ne doit pas utiliser ces éléments : elle passe par le `canvas`.
