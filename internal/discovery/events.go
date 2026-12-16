package discovery

import "github.com/AbdelRMB/NEXORA/internal/core"

// Events published on the bus during a scan.
const (
	EventStarted            core.EventName = "discovery.started"
	EventProgress           core.EventName = "discovery.progress"
	EventRootCompleted      core.EventName = "discovery.rootCompleted"
	EventProjectsDiscovered core.EventName = "discovery.projectsDiscovered"
	EventProjectsMissing    core.EventName = "discovery.projectsMissing"
	EventCompleted          core.EventName = "discovery.completed"
	EventFailed             core.EventName = "discovery.failed"
)

// Started is the payload of EventStarted.
type Started struct {
	RunID string   `json:"runId"`
	Mode  Mode     `json:"mode"`
	Roots []string `json:"roots"`
}

// RootState is the progress state of a root.
type RootState string

// Root states.
const (
	RootPending   RootState = "pending"
	RootRunning   RootState = "running"
	RootDone      RootState = "done"
	RootCancelled RootState = "cancelled"
	// RootUnavailable: the drive disappeared (unplugged, network lost)
	// during the walk. Its projects are not marked missing.
	RootUnavailable RootState = "unavailable"
)

// RootProgress is the progress of one root.
type RootProgress struct {
	Path      string    `json:"path"`
	State     RootState `json:"state"`
	Totals    Totals    `json:"totals"`
	Current   string    `json:"current"`   // folder being listed
	PerSecond float64   `json:"perSecond"` // folders listed per second
}

// Progress is the payload of EventProgress and the live status of a scan.
type Progress struct {
	RunID     string         `json:"runId"`
	Mode      Mode           `json:"mode"`
	StartedAt int64          `json:"startedAt"` // milliseconds since the epoch
	ElapsedMs int64          `json:"elapsedMs"`
	Roots     []RootProgress `json:"roots"`
	Totals    Totals         `json:"totals"`
}

// RootCompleted is the payload of EventRootCompleted.
type RootCompleted struct {
	RunID     string `json:"runId"`
	Path      string `json:"path"`
	Totals    Totals `json:"totals"`
	Cancelled bool   `json:"cancelled"`
}

// DiscoveredRef is a project added to the catalogue by a scan.
type DiscoveredRef struct {
	ID     string `json:"id"`
	Name   string `json:"name"`
	Path   string `json:"path"`
	GitHub bool   `json:"github"`
}

// ProjectsDiscovered is the payload of EventProjectsDiscovered, published
// for each batch of new projects.
type ProjectsDiscovered struct {
	RunID    string          `json:"runId"`
	Projects []DiscoveredRef `json:"projects"`
}

// ProjectsMissing is the payload of EventProjectsMissing.
type ProjectsMissing struct {
	IDs []string `json:"ids"`
}

// Completed is the payload of EventCompleted.
type Completed struct {
	RunID      string `json:"runId"`
	Totals     Totals `json:"totals"`
	New        int64  `json:"new"` // projects added to the catalogue
	Missing    int64  `json:"missing"`
	DurationMs int64  `json:"durationMs"`
	Cancelled  bool   `json:"cancelled"`
}

// Failed is the payload of EventFailed.
type Failed struct {
	RunID string         `json:"runId"`
	Code  core.ErrorCode `json:"code"`
}
