package settings

// Keys of the project discovery settings.
const (
	KeyDiscoveryMode        = "discovery.mode"
	KeyDiscoveryNested      = "discovery.nestedRepositories"
	KeyDiscoveryFollowLinks = "discovery.followSymlinks"
	KeyDiscoveryBare        = "discovery.includeBare"
	KeyDiscoveryConcurrency = "discovery.concurrency"
	KeyDiscoveryMaxDepth    = "discovery.maxDepth"
	// Background work.
	KeyDiscoveryVerifyInterval = "discovery.verifyInterval" // minutes, 0 = off
	KeyDiscoveryWatchLimit     = "discovery.watchLimit"     // repositories, 0 = off
	KeyDiscoveryRescanInterval = "discovery.rescanInterval" // hours, 0 = off
	KeyDiscoveryRescanIdle     = "discovery.rescanWhenIdle"
	KeyDiscoveryRescanOnAC     = "discovery.rescanOnPower"
	KeyDiscoveryPauseOnBattery = "discovery.pauseOnBattery"
	KeyDiscoveryThrottle       = "discovery.throttleWhenBusy"
	KeyDiscoverySubmodules     = "discovery.submodulesAsProjects"
)

// DiscoveryDefinitions returns the settings of project discovery.
func DiscoveryDefinitions() []Definition {
	return []Definition{
		{Key: KeyDiscoveryMode, Kind: Enum, Default: "full_computer", Options: []string{"full_computer", "selected_roots"}, Category: "discovery"},
		{Key: KeyDiscoveryNested, Kind: Bool, Default: false, Category: "discovery"},
		{Key: KeyDiscoveryFollowLinks, Kind: Bool, Default: false, Category: "discovery"},
		{Key: KeyDiscoveryBare, Kind: Bool, Default: false, Category: "discovery"},
		// 0 picks the number of workers from the drive type.
		{Key: KeyDiscoveryConcurrency, Kind: Int, Default: int64(0), Min: 0, Max: 16, Category: "discovery"},
		{Key: KeyDiscoveryMaxDepth, Kind: Int, Default: int64(64), Min: 1, Max: 64, Category: "discovery"},
		{Key: KeyDiscoveryVerifyInterval, Kind: Int, Default: int64(15), Min: 0, Max: 1440, Category: "discovery"},
		{Key: KeyDiscoveryWatchLimit, Kind: Int, Default: int64(100), Min: 0, Max: 1000, Category: "discovery"},
		{Key: KeyDiscoveryRescanInterval, Kind: Int, Default: int64(24), Min: 0, Max: 168, Category: "discovery"},
		{Key: KeyDiscoveryRescanIdle, Kind: Bool, Default: true, Category: "discovery"},
		{Key: KeyDiscoveryRescanOnAC, Kind: Bool, Default: true, Category: "discovery"},
		{Key: KeyDiscoveryPauseOnBattery, Kind: Bool, Default: true, Category: "discovery"},
		{Key: KeyDiscoveryThrottle, Kind: Bool, Default: true, Category: "discovery"},
		{Key: KeyDiscoverySubmodules, Kind: Bool, Default: false, Category: "discovery"},
	}
}
