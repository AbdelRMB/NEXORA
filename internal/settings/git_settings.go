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
