//go:build !windows

package process

// snapshot is not implemented outside Windows: no descendant is reported.
func snapshot() ([]ProcInfo, error) { return nil, nil }
