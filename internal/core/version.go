package core

// Build information. Release builds override these values with
// -ldflags "-X github.com/AbdelRMB/NEXORA/internal/core.<Name>=<value>".
var (
	// Version is the application version.
	Version = "0.0.0-dev"
	// Commit is the Git commit the binary was built from.
	Commit = "unknown"
	// GitHubClientID is the public OAuth client ID of the GitHub app. It is
	// not a secret (Device Flow needs no client secret).
	GitHubClientID = ""
)
