//go:build !windows

package platform

// CurrentActivity is unknown outside Windows for now.
func CurrentActivity() Activity { return Activity{Power: PowerUnknown} }

func systemTimes() (idle, total uint64, ok bool) { return 0, 0, false }
