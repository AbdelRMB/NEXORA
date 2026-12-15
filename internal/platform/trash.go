package platform

import "errors"

var (
	// ErrTrashUnsupported is returned when the system has no recycle bin NEXORA can use.
	ErrTrashUnsupported = errors.New("recycle bin not supported")
	// ErrTrashAborted is returned when the user declines the system warning (for example,
	// a folder too large for the recycle bin would have been destroyed).
	ErrTrashAborted = errors.New("move to recycle bin aborted")
)
