//go:build !dev

package main

// devBrowserArgs adds nothing in release builds.
func devBrowserArgs() []string { return nil }
