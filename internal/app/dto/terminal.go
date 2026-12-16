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
}
