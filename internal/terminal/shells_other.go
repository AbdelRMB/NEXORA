//go:build !windows

package terminal

import "strings"

// Shells are only detected on Windows for now (TERMINAL-011).
const isWindows = false

func gitInstallPath() string { return "" }

func fileVersion(string) string { return "" }

func splitArgs(line string) ([]string, error) { return strings.Fields(line), nil }
