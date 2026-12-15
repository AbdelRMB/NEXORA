//go:build !windows

package process

import (
	"os"
	"os/exec"
	"syscall"
)

// tree runs the process in its own process group so that the whole group
// can be signalled.
type tree struct {
	pgid int
}

func prepareTree(cmd *exec.Cmd) *tree {
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	t := &tree{}
	cmd.Cancel = func() error {
		// SIGTERM first; exec kills the leader with SIGKILL after WaitDelay
		// and release() kills what is left of the group.
		return syscall.Kill(-cmd.Process.Pid, syscall.SIGTERM)
	}
	return t
}

func (t *tree) attach(p *os.Process) error {
	t.pgid = p.Pid
	return nil
}

func (t *tree) release() {
	if t.pgid > 0 {
		_ = syscall.Kill(-t.pgid, syscall.SIGKILL)
		t.pgid = 0
	}
}
