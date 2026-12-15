package discovery

import (
	"os/exec"
)

// makeDirLink creates a junction, which needs no privilege.
func makeDirLink(target, link string) error {
	return exec.Command("cmd", "/c", "mklink", "/J", link, target).Run() //nolint:gosec // test helper with paths from t.TempDir
}
