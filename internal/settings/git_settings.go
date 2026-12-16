package settings

// KeyGitPath is the git program to run: empty uses the git found in the
// PATH, otherwise an absolute path to the executable.
const KeyGitPath = "git.path"

// GitDefinitions returns the settings of the Git module.
func GitDefinitions() []Definition {
	return []Definition{
		{Key: KeyGitPath, Kind: String, Default: "", MaxLength: 1024, Category: "git"},
	}
}
