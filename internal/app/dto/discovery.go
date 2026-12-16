package dto

import "github.com/AbdelRMB/NEXORA/internal/discovery"

// DiscoveryVolume is a drive of the computer, as offered for scanning.
type DiscoveryVolume struct {
	ID         string `json:"id"`
	Root       string `json:"root"`
	Label      string `json:"label"`
	Kind       string `json:"kind"` // fixed, removable, network, ram, optical, unknown
	FileSystem string `json:"fileSystem"`
	// SSD is null when the drive type is unknown.
	SSD      *bool  `json:"ssd"`
	Total    uint64 `json:"total"` // bytes
	Free     uint64 `json:"free"`  // bytes
	Included bool   `json:"included"`
	Present  bool   `json:"present"` // false for a drive known but unplugged
	// LastScannedAt is in milliseconds since the epoch, 0 if never scanned.
	LastScannedAt int64 `json:"lastScannedAt"`
}

// DiscoveryRoot is a folder of the "selected folders" mode.
type DiscoveryRoot struct {
	ID        string `json:"id"`
	Path      string `json:"path"`
	CreatedAt int64  `json:"createdAt"`
}

// DiscoveryStatus is the state of project discovery.
type DiscoveryStatus struct {
	Running bool   `json:"running"`
	JobID   string `json:"jobId"`
	// JobState is the state of the background job (running, paused…).
	JobState string `json:"jobState"`
	// Progress is set while a scan runs.
	Progress *discovery.Progress `json:"progress"`
}

// DiscoveryRun is a past or running scan.
type DiscoveryRun struct {
	ID         string `json:"id"`
	Mode       string `json:"mode"`
	Status     string `json:"status"` // running, completed, cancelled, failed
	StartedAt  int64  `json:"startedAt"`
	FinishedAt int64  `json:"finishedAt"` // 0 while running
	Visited    int64  `json:"visited"`
	Pruned     int64  `json:"pruned"`
	Denied     int64  `json:"denied"`
	Repos      int64  `json:"repos"`
	GitHub     int64  `json:"github"`
	Projects   int64  `json:"projects"`
	ErrorCode  string `json:"errorCode"`
}

// ExclusionTest tells whether a folder would be skipped by scans.
type ExclusionTest struct {
	Excluded bool            `json:"excluded"`
	Rule     *discovery.Rule `json:"rule"`
}
