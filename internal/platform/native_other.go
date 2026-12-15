//go:build !windows

package platform

import (
	"fmt"
	"os"
	"strings"
)

// UserLocale returns the user's locale from the environment as a BCP 47 tag
// (e.g. "fr-FR"), or "" if none is set.
func UserLocale() string {
	for _, name := range []string{"LC_ALL", "LC_MESSAGES", "LANG"} {
		if v := os.Getenv(name); v != "" && v != "C" && v != "POSIX" {
			v, _, _ = strings.Cut(v, ".")
			return strings.ReplaceAll(v, "_", "-")
		}
	}
	return ""
}

// ShowFatalError prints the error on stderr.
func ShowFatalError(title, message string) {
	fmt.Fprintf(os.Stderr, "%s: %s\n", title, message)
}
