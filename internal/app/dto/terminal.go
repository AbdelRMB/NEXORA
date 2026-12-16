package dto

// TerminalShell is a shell that a terminal can run.
type TerminalShell struct {
	ID string `json:"id"`
	// Kind is pwsh, powershell, cmd, gitbash, wsl or custom; the interface
	// names it.
	Kind    string `json:"kind"`
	Path    string `json:"path"`
	Version string `json:"version"` // PowerShell 7 only
	Distro  string `json:"distro"`  // WSL only
	Default bool   `json:"default"`
	// ErrorCode tells why the custom shell cannot be started.
	ErrorCode string `json:"errorCode"`
}

// TerminalSession is an open terminal. Its output and input go through
// the "terminal" stream, not through bound methods.
type TerminalSession struct {
	ID        string `json:"id"`
	ShellID   string `json:"shellId"`
	ShellKind string `json:"shellKind"`
	Dir       string `json:"dir"`
	CreatedAt int64  `json:"createdAt"`
	Exited    bool   `json:"exited"`
	ExitCode  int    `json:"exitCode"`
	Title     string `json:"title"`
	ProjectID string `json:"projectId"`
	ProfileID string `json:"profileId"`
	CommandID string `json:"commandId"`
	// RunsCommand: the shell runs a command and ends with its exit code.
	RunsCommand bool `json:"runsCommand"`
}

// TerminalOpenRequest opens a terminal: a profile, or a shell, in a
// project (or the home folder).
type TerminalOpenRequest struct {
	ShellID   string `json:"shellId"` // "" : the shell of the profile, or the default one
	ProjectID string `json:"projectId"`
	ProfileID string `json:"profileId"`
	Title     string `json:"title"`
	Cols      int    `json:"cols"`
	Rows      int    `json:"rows"`
}

// TerminalActivity tells whether a program runs in a terminal.
type TerminalActivity struct {
	ID      string `json:"id"`
	Busy    bool   `json:"busy"`
	Program string `json:"program"` // the most recent one, without ".exe"
}

// TerminalProfile describes how to open a terminal.
type TerminalProfile struct {
	ID        string            `json:"id"`
	ProjectID string            `json:"projectId"` // "" : global
	Name      string            `json:"name"`
	Kind      string            `json:"kind"` // general, frontend, backend, tests, git, custom
	ShellID   string            `json:"shellId"`
	Args      string            `json:"args"`
	DirMode   string            `json:"dirMode"` // project, relative, custom, home
	DirValue  string            `json:"dirValue"`
	Env       map[string]string `json:"env"`
	Startup   string            `json:"startup"`
	// Approved: the startup command, as it is, was approved and runs.
	Approved bool   `json:"approved"`
	Icon     string `json:"icon"`
	Color    string `json:"color"`
}

// TerminalCommand is a saved command.
type TerminalCommand struct {
	ID        string `json:"id"`
	ProjectID string `json:"projectId"`
	Name      string `json:"name"`
	Command   string `json:"command"`
	Dir       string `json:"dir"`
	ProfileID string `json:"profileId"`
	Favorite  bool   `json:"favorite"`
	Button    bool   `json:"button"`
	Approved  bool   `json:"approved"`
	RunCount  int64  `json:"runCount"`
	LastRunAt int64  `json:"lastRunAt"`
}

// TerminalSuggestion is a command found in a manifest of the project.
type TerminalSuggestion struct {
	Name    string `json:"name"`
	Command string `json:"command"`
	Dir     string `json:"dir"`
	Source  string `json:"source"`
}

// TerminalRunRequest runs a saved command or a suggestion.
type TerminalRunRequest struct {
	CommandID  string              `json:"commandId"`
	Suggestion *TerminalSuggestion `json:"suggestion"`
	ProjectID  string              `json:"projectId"`
	// Approve: the user saw the command and accepted it; Remember: do not
	// ask again for this text (saved commands only).
	Approve  bool `json:"approve"`
	Remember bool `json:"remember"`
	// Target: "new" terminal (named after the command) or "active" (typed
	// in SessionID).
	Target    string `json:"target"`
	SessionID string `json:"sessionId"`
	Cols      int    `json:"cols"`
	Rows      int    `json:"rows"`
}

// TerminalHistoryEntry is a command run by the application.
type TerminalHistoryEntry struct {
	ID        string `json:"id"`
	CommandID string `json:"commandId"`
	ProjectID string `json:"projectId"`
	Name      string `json:"name"`
	Command   string `json:"command"`
	RanAt     int64  `json:"ranAt"`
	// HasExitCode is false when the command was typed in a shell.
	HasExitCode bool  `json:"hasExitCode"`
	ExitCode    int64 `json:"exitCode"`
}

// TerminalSavedSession is a terminal to restore.
type TerminalSavedSession struct {
	ID        string `json:"id"`
	Title     string `json:"title"`
	ShellID   string `json:"shellId"`
	ProfileID string `json:"profileId"`
	ProjectID string `json:"projectId"`
	Dir       string `json:"dir"`
	Exited    bool   `json:"exited"`
	Content   string `json:"content"`
}

// TerminalLayout is what restores the terminals: the tabs and splits
// (opaque JSON of the interface) and their terminals.
type TerminalLayout struct {
	Layout   string                 `json:"layout"`
	Sessions []TerminalSavedSession `json:"sessions"`
	// Restore and RestoreContent mirror the settings.
	Restore        bool `json:"restore"`
	RestoreContent bool `json:"restoreContent"`
}
