# GitHub

## Connect

1. In *Settings › GitHub*, select *Connect to GitHub*, then *Get a code*.
2. Select *Copy the code and open GitHub*, paste the code on github.com and approve.

You never type your password in NEXORA. The connection is kept in the Windows Credential Manager, and stays valid from one start to the next.

### Permissions

NEXORA first asks for your repositories, your organisations and your e-mail address. A feature that needs more (workflows, notifications, gists, deleting a repository…) asks for it when you use it. *Settings › GitHub* lists what was granted.

### Organisations

An organisation can restrict third-party applications. Its repositories are then marked as restricted: ask an owner to approve NEXORA in the settings of the organisation.

### Several accounts

Add them in *Settings › GitHub*. The main account is used everywhere, unless you choose another one for an owner or a repository. Git itself keeps its own credentials for push and pull.

### GitHub Enterprise

If your company has its own server, type its name in *Settings › GitHub*, under *GitHub server*, with the client ID of an OAuth App that an administrator created on that server, with the device flow enabled. Then select *Use this server*. NEXORA disconnects your accounts and starts again. Then connect as on github.com.

NEXORA works with one server at a time. Clear the field to go back to github.com.

## What you can do

The *GitHub* page lists the GitHub repositories of the computer and compares them with github.com. For each one:

- pull requests: read, review, comment, create, merge;
- issues, projects, discussions and wiki;
- Actions: runs, steps, logs, start and cancel, secrets and variables;
- releases, code, commits, statistics, security alerts and packages;
- administration: access, rules of the branches, webhooks, Pages.

*My pull requests* gathers those to review, those you opened and those assigned to you. *Explore* finds any repository, and clones it, stars it or forks it.

An action that changes something for other people asks for your confirmation first. Deleting or transferring a repository asks you to type its name.

## Limits

- Images and avatars of github.com are not shown: NEXORA loads no remote image.
- GitHub limits the number of requests per hour. *Settings › GitHub* shows what is left; the last known information stays visible.
- Offline, the last known information is shown with its date.
- Billing, the security of your account and creating an organisation are only on github.com.
