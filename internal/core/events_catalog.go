package core

// Event catalogue. Every event and its payload is documented in
// Documentation.md. Payloads never contain secrets or file content.
const (
	// EventBusLagged is delivered to a subscriber that missed events because
	// it was too slow. It must resynchronise its state. No payload.
	EventBusLagged EventName = "core.busLagged"
	// EventAppReady is published once the window is shown. Payload: AppReady.
	EventAppReady EventName = "app.ready"
	// EventSettingsChanged is published after settings were written.
	// Payload: SettingsChanged.
	EventSettingsChanged EventName = "settings.changed"
	// EventJobProgress reports the progress of a background job.
	// Payload: JobProgress.
	EventJobProgress EventName = "jobs.progress"
	// EventJobFinished is published when a job ends (success, failure or
	// cancellation). Payload: JobFinished.
	EventJobFinished EventName = "jobs.finished"
)

// AppReady is the payload of EventAppReady.
type AppReady struct {
	Version string `json:"version"`
}

// SettingsChanged is the payload of EventSettingsChanged.
type SettingsChanged struct {
	Keys []string `json:"keys"`
}

// JobState is the lifecycle state of a background job.
type JobState string

// Job states.
const (
	JobQueued    JobState = "queued"
	JobRunning   JobState = "running"
	JobPaused    JobState = "paused"
	JobSucceeded JobState = "succeeded"
	JobFailed    JobState = "failed"
	JobCancelled JobState = "cancelled"
)

// JobProgress is the payload of EventJobProgress.
type JobProgress struct {
	ID      ID       `json:"id"`
	Kind    string   `json:"kind"`
	State   JobState `json:"state"`
	Done    int64    `json:"done"`
	Total   int64    `json:"total"`
	Phase   string   `json:"phase,omitempty"`
	Message string   `json:"message,omitempty"`
}

// JobFinished is the payload of EventJobFinished.
type JobFinished struct {
	ID    ID        `json:"id"`
	Kind  string    `json:"kind"`
	State JobState  `json:"state"`
	Code  ErrorCode `json:"code,omitempty"`
}
