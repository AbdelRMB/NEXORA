# Tests

> **Migration vers Rust décidée** ([ADR-0011](./adr/0011-migration-rust-skia.md), interface avec GPUI : [ADR-0012](./adr/0012-interface-gpui.md)) : ce document décrit la version actuelle (Go, Wails, React). La cible est décrite dans la section [Migration vers Rust](#migration-vers-rust).

Conventions et outils de test du projet. Les commandes sont dans [DEVELOPMENT.md](./DEVELOPMENT.md#2-commandes).

## 1. Niveaux

| Niveau | Où | Lancement | Contenu |
|---|---|---|---|
| Unitaire Go | `*_test.go` à côté du code, même paquet | `task test:go` | Logique pure, parseurs, règles, services avec leurs dépendances simulées |
| Windows | `*_windows_test.go` (contrainte de build implicite `windows`) ; l'équivalent pour les autres systèmes porte `//go:build !windows` ou le suffixe `_other` | `task test:go` sous Windows | ConPTY, Job Objects, registre, attributs de fichiers, jonctions |
| Avec un programme réel | Tests qui lancent `git`, `cmd.exe`… dans un dossier temporaire | `task test:go` | Ignorés (`t.Skip`) si le programme n'est pas installé ; jamais la configuration de l'utilisateur (voir `gitrepo.Env`) |
| Intégration Go | Fichiers avec `//go:build integration` | `task test:integration` | Tests qui touchent la machine au-delà des dossiers temporaires (vrais volumes, réseau). Aucun pour l'instant |
| Frontend | `*.test.ts(x)` à côté du code | `task test:web` | Vitest et jsdom, backend simulé |

`task test` lance les tests Go puis ceux du frontend. La CI lance aussi `go test -race`, qui exige un compilateur C (MinGW-w64 sous Windows).

## 2. Règles d'écriture

- **Nommage** : `TestSujet_Comportement` ou une phrase (`TestRescanMarksMissingAndKeepsIgnored`) ; en frontend, `describe("sujet")` et `it("fait quelque chose")`, en anglais.
- **Tests en table** pour les variantes d'un même comportement : `cases := []struct{ name string; … }` puis `t.Run(tc.name, …)`.
- **`t.Parallel()`** seulement pour les tests sans état global (pas de `t.Setenv`, pas de mocks partagés).
- **Aucune dépendance au poste** : dossiers créés par `t.TempDir()`, horloge `core.NewFakeClock` quand une date compte, variables d'environnement par `t.Setenv`.
- **Processus** : un test ne lance un programme que par `internal/process` (directement ou via `gitrepo`), jamais par `os/exec`, sauf le test du paquet `process` lui-même.
- **Données personnelles** : aucun chemin réel, nom d'utilisateur ou identifiant dans les tests et les fixtures ; un faux jeton se construit à l'exécution (`"ghp_" + strings.Repeat("a", 36)`).
- **Frontend** : interroger le DOM par rôle et nom accessible (`getByRole("button", { name: "Restart" })`), comme un utilisateur ; textes attendus en anglais (`initI18n("en")`).

## 3. Outils Go (`internal/testutil`)

Importés uniquement par des fichiers `_test.go`.

| Paquet | Rôle |
|---|---|
| `testdb` | `Open(tb)` : base SQLite temporaire avec toutes les migrations ; `OpenWithClock` ; `Exec` ; `InsertProject` (projet, technologies, tags, dépôt Git avec son statut, remote principal) |
| `fstree` | Arborescences synthétiques pour la découverte : `Repo` (métadonnées minimales d'un dépôt, sans lancer `git`), `Bare`, `Worktree`, `Submodule`, `NodePackage`, `Deep` (chemins de plus de 260 caractères), `Link` et `Loop` (jonction sous Windows, sans privilège ni `mklink`), `Denied` (dossier illisible, rétabli en fin de test), `Generate` (arbre reproductible par graine, pour les benchmarks) |
| `gitrepo` | Dépôts réels créés avec le `git` installé : `Commit`, `Branch`, `Checkout`, `Merge`, `Conflict`, `Rename`, `Binary`, `CRLF`, noms Unicode, `Remote` (remote bare local, push et upstream), `Clone`, `Submodule`, `Worktree`. Identité et dates fixes : les identifiants de commit sont reproductibles. Configuration Git de l'utilisateur jamais lue |

Exemple :

```go
func TestSomething(t *testing.T) {
	d := testdb.Open(t)
	testdb.InsertProject(t, d, testdb.Project{ID: "a", Repo: &testdb.Repository{}})

	r := gitrepo.New(t) // ignoré si git n'est pas installé
	r.Commit("init", map[string]string{"a.txt": "a"})
	r.Conflict("c.txt")
}
```

## 4. Outils frontend (`frontend/src/test`, `frontend/src/mocks`)

| Fichier | Rôle |
|---|---|
| `mocks/bindings.ts` | Remplace les bindings Wails et le runtime (alias Vite en test et en mode `dev:web`) : services typés, événements (`mockEmit`), terminal simulé (`MockTerminalSocket`), presse-papiers, navigateur. `resetMocks()` après chaque test |
| `test/setup.ts` | API absentes de jsdom (`matchMedia`, `ResizeObserver`, capture du pointeur…), remise à zéro des mocks, du terminal et du stockage local après chaque test |
| `test/render.tsx` | `renderWithProviders` (QueryClient de test, infobulles, `userEvent`), `expectNoA11yViolations` (axe-core) |
| `test/factories.ts` | `createTestQueryClient` (sans nouvel essai), `makeProject`, `makeJob`, `makeShell`, `makeTerminalSession` |

Benchmarks et mesures des risques du prototype : [PERFORMANCE.md](./PERFORMANCE.md).

Contrôles propres au frontend : `src/app/pseudo.test.tsx` vérifie qu'aucun texte visible n'échappe aux traductions (pseudo-langue), et `pnpm i18n:check` que chaque clé existe en anglais et en français.

## Migration vers Rust

| Actuel | Version Rust |
|---|---|
| `go test`, tests en table, fuzzing natif | `cargo test`, `proptest`, `cargo-fuzz` |
| `internal/testutil` (`testdb`, `fstree`, `gitrepo`) | Crate de test équivalent, mêmes fabriques |
| Vitest, Testing Library, mocks des bindings | `TestAppContext` de GPUI (sans fenêtre visible), simulation de frappes et de clics, recherche des éléments par rôle et par nom d'accessibilité, captures `insta` |
| axe-core | Vérification de l'arbre d'accessibilité (rôle, nom, état de chaque contrôle) et contraste AA des tokens |
| Pseudo-localisation (captures) | Reprise sur le rendu natif |
| Mesures de performance | Bancs `criterion`, mesures de mémoire et de latence (voir [PERFORMANCE.md](./PERFORMANCE.md#migration-vers-rust)) |

Chaque test existant est porté avant que sa phase de migration soit terminée.
