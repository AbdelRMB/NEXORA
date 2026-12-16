package editors

import "golang.org/x/sys/windows"

// splitArgs splits a command line with the rules of Windows.
func splitArgs(s string) ([]string, error) { return windows.DecomposeCommandLine(s) }
