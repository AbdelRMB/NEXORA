# GitHub

## Se connecter

1. Dans *Paramètres › GitHub*, choisissez *Se connecter à GitHub*, puis *Obtenir un code*.
2. Choisissez *Copier le code et ouvrir GitHub*, collez le code sur github.com et approuvez.

Vous ne saisissez jamais votre mot de passe dans NEXORA. La connexion est gardée dans le Gestionnaire d’identification de Windows ; elle reste valable d’un démarrage à l’autre.

### Autorisations

NEXORA demande d’abord l’accès à vos dépôts, à vos organisations et à votre adresse e-mail. Une fonction qui a besoin de plus (workflows, notifications, gists, suppression d’un dépôt…) le demande quand vous l’utilisez. *Paramètres › GitHub* montre ce qui a été accordé.

### Organisations

Une organisation peut restreindre les applications tierces. Ses dépôts sont alors signalés comme restreints : demandez à un propriétaire d’approuver NEXORA dans les paramètres de l’organisation.

### Plusieurs comptes

Ajoutez-les dans *Paramètres › GitHub*. Le compte principal sert partout, sauf si vous en choisissez un autre pour un propriétaire ou un dépôt. Git garde ses propres identifiants pour le push et le pull.

### GitHub Enterprise

Si votre entreprise a son propre serveur, saisissez son nom dans *Paramètres › GitHub*, sous *Serveur GitHub*, avec le client ID d’une OAuth App créée sur ce serveur par un administrateur, avec le device flow activé. Choisissez ensuite *Utiliser ce serveur*. NEXORA déconnecte vos comptes et redémarre. Connectez-vous ensuite comme sur github.com.

NEXORA travaille avec un serveur à la fois. Videz le champ pour revenir à github.com.

## Ce que vous pouvez faire

La page *GitHub* liste les dépôts GitHub de l’ordinateur et les compare à github.com. Pour chacun :

- pull requests : lire, relire, commenter, créer, fusionner ;
- issues, projects, discussions et wiki ;
- Actions : exécutions, étapes, logs, lancement et annulation, secrets et variables ;
- releases, code, commits, statistiques, alertes de sécurité et paquets ;
- administration : accès, règles des branches, webhooks, Pages.

*Mes pull requests* réunit celles à relire, les vôtres et celles qui vous sont assignées. *Explorer* trouve n’importe quel dépôt, pour le cloner, lui donner une étoile ou le forker.

Une action qui change quelque chose pour d’autres personnes demande d’abord votre confirmation. Supprimer ou transférer un dépôt demande de saisir son nom.

## Limites

- Les images et les avatars de github.com ne sont pas affichés : NEXORA ne charge aucune image distante.
- GitHub limite le nombre de requêtes par heure. *Paramètres › GitHub* montre ce qu’il en reste ; les dernières informations connues restent visibles.
- Hors ligne, les dernières informations connues sont affichées avec leur date.
- La facturation, la sécurité de votre compte et la création d’une organisation ne se font que sur github.com.
