package settings

// Keys of the project discovery settings.
const (
	KeyDiscoveryMode        = "discovery.mode"
	KeyDiscoveryNonGit      = "discovery.detectNonGit"
	KeyDiscoveryNested      = "discovery.nestedRepositories"
	KeyDiscoveryFollowLinks = "discovery.followSymlinks"
	KeyDiscoveryBare        = "discovery.includeBare"
	KeyDiscoveryConcurrency = "discovery.concurrency"
	KeyDiscoveryMaxDepth    = "discovery.maxDepth"
	// KeyDiscoveryOnboarded is set once the first-run assistant is done.
	KeyDiscoveryOnboarded = "discovery.onboarded"
)

// DiscoveryDefinitions returns the settings of project discovery.
func DiscoveryDefinitions() []Definition {
	return []Definition{
		{Key: KeyDiscoveryMode, Kind: Enum, Default: "full_computer", Options: []string{"full_computer", "selected_roots"}, Category: "discovery"},
		{Key: KeyDiscoveryNonGit, Kind: Bool, Default: true, Category: "discovery"},
		{Key: KeyDiscoveryNested, Kind: Bool, Default: false, Category: "discovery"},
		{Key: KeyDiscoveryFollowLinks, Kind: Bool, Default: false, Category: "discovery"},
		{Key: KeyDiscoveryBare, Kind: Bool, Default: false, Category: "discovery"},
		// 0 picks the number of workers from the drive type.
		{Key: KeyDiscoveryConcurrency, Kind: Int, Default: int64(0), Min: 0, Max: 16, Category: "discovery"},
		{Key: KeyDiscoveryMaxDepth, Kind: Int, Default: int64(64), Min: 1, Max: 64, Category: "discovery"},
		{Key: KeyDiscoveryOnboarded, Kind: Bool, Default: false, Category: "discovery", Hidden: true},
	}
}
