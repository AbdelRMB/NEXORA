package platform

import "errors"

// ErrRevealUnsupported is returned when the system has no file manager
// NEXORA can open.
var ErrRevealUnsupported = errors.New("reveal in file manager not supported")
