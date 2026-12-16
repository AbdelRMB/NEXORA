//go:build !windows

package process

import (
	"errors"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// PTY is a program running in a pseudo terminal. Only Windows (ConPTY) is
// supported for now; other systems come with TERMINAL-011.
type PTY struct{ done chan struct{} }

var errNoPTY = errors.New("pseudo terminals are not supported on this system")

// StartPTY returns UNSUPPORTED_PLATFORM outside Windows.
func StartPTY(c PTYCmd) (*PTY, error) {
	if err := c.validate(); err != nil {
		return nil, err
	}
	return nil, core.E(core.CodeUnsupportedPlatform, errNoPTY)
}

// Read is never reached: StartPTY fails on this system.
func (p *PTY) Read([]byte) (int, error) { return 0, errNoPTY }

// Write is never reached: StartPTY fails on this system.
func (p *PTY) Write([]byte) (int, error) { return 0, errNoPTY }

// Resize is never reached: StartPTY fails on this system.
func (p *PTY) Resize(int, int) error { return errNoPTY }

// Pid is never reached: StartPTY fails on this system.
func (p *PTY) Pid() int { return 0 }

// Done is never reached: StartPTY fails on this system.
func (p *PTY) Done() <-chan struct{} { return p.done }

// ExitCode is never reached: StartPTY fails on this system.
func (p *PTY) ExitCode() int { return 0 }

// Close is never reached: StartPTY fails on this system.
func (p *PTY) Close() error { return nil }
