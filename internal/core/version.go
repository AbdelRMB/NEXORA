package core

// Version is the application version. Release builds override it with
// -ldflags "-X github.com/AbdelRMB/NEXORA/internal/core.Version=<version>".
var Version = "0.0.0-dev"

// Commit is the Git commit the binary was built from, injected the same way.
var Commit = "unknown"
