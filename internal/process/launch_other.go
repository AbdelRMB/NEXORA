//go:build !windows

package process

import (
	"os/exec"
	"syscall"
)

// detach starts the program in its own session.
func detach(cmd *exec.Cmd) {
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
}
