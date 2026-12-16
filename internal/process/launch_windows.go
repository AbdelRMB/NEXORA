package process

import (
	"os/exec"
	"syscall"

	"golang.org/x/sys/windows"
)

// detach starts the program in its own process group, without console.
func detach(cmd *exec.Cmd) {
	cmd.SysProcAttr = &syscall.SysProcAttr{
		CreationFlags: windows.DETACHED_PROCESS | windows.CREATE_NEW_PROCESS_GROUP,
	}
}
