package settings

// Keys of the Git settings.
const (
	// KeyGitPath is the git program to run: empty uses the git found in the
	// PATH, otherwise an absolute path to the executable.
	KeyGitPath = "git.path"
	// KeyGitPullStrategy: ff-only (default), rebase or merge.
	KeyGitPullStrategy = "git.pullStrategy"
	// KeyGitAutoFetch fetches the favourite and recently opened
	// repositories periodically (off by default).
	KeyGitAutoFetch = "git.autoFetch"
	// KeyGitAutoFetchInterval is the period of the automatic fetch, in
	// minutes (5 at least).
	KeyGitAutoFetchInterval = "git.autoFetchInterval"
	// KeyGitProtectedBranches lists the branches on which a commit asks
	// for a confirmation, separated by commas.
	KeyGitProtectedBranches = "git.protectedBranches"
)

// GitDefinitions returns the settings of the Git module.
func GitDefinitions() []Definition {
	return []Definition{
		{Key: KeyGitPath, Kind: String, Default: "", MaxLength: 1024, Category: "git"},
		{Key: KeyGitPullStrategy, Kind: Enum, Default: "ff-only", Options: []string{"ff-only", "rebase", "merge"}, Category: "git"},
		{Key: KeyGitAutoFetch, Kind: Bool, Default: false, Category: "git"},
		{Key: KeyGitAutoFetchInterval, Kind: Int, Default: int64(15), Min: 5, Max: 1440, Category: "git"},
		{Key: KeyGitProtectedBranches, Kind: String, Default: "main, master", MaxLength: 512, Category: "git"},
	}
}

// KeyGitHubSyncInterval is the period of the GitHub refresh: off, 15, 60
// or 360 minutes. It never runs git fetch.
const KeyGitHubSyncInterval = "github.syncInterval"

// GitHubDefinitions returns the settings of the GitHub module.
func GitHubDefinitions() []Definition {
	return []Definition{
		{Key: KeyGitHubSyncInterval, Kind: Enum, Default: "60", Options: []string{"off", "15", "60", "360"}, Category: "github"},
	}
}
