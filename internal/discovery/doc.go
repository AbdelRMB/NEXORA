// Package discovery finds Git repositories and projects across the drives
// of the computer. Scanning is read-only: no file is created, changed or
// opened in a way that would download a cloud placeholder.
//
// Allowed internal dependencies: core, platform, db, process, projects, git, github.
package discovery
