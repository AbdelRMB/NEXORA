package dto

// Job is a background job shown in the status bar.
type Job struct {
	ID      string `json:"id"`
	Kind    string `json:"kind"`
	State   string `json:"state"`
	Done    int64  `json:"done"`
	Total   int64  `json:"total"`
	Phase   string `json:"phase,omitempty"`
	Message string `json:"message,omitempty"`
	// CreatedAt is in milliseconds since the epoch.
	CreatedAt int64 `json:"createdAt"`
}
