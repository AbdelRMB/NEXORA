//go:build dev

package main

import (
	"os"
	"strconv"
)

// devBrowserArgs opens the WebView2 debugging port given by
// NEXORA_REMOTE_DEBUGGING_PORT (1024 to 65535), to measure or inspect the
// interface from a script. Development builds only: release builds never
// open this port.
func devBrowserArgs() []string {
	port, err := strconv.Atoi(os.Getenv("NEXORA_REMOTE_DEBUGGING_PORT"))
	if err != nil || port < 1024 || port > 65535 {
		return nil
	}
	return []string{"--remote-debugging-port=" + strconv.Itoa(port)}
}
