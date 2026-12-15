//go:build !windows && !linux

package process

func isZombie(int) bool { return false }
