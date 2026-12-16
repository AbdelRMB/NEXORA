package platform

import (
	"os"
	"testing"
	"time"
)

func TestWaitProcessExit(t *testing.T) {
	if !WaitProcessExit(1<<29, time.Second) {
		t.Error("a process that does not exist is not gone")
	}
	start := time.Now()
	if WaitProcessExit(os.Getpid(), 100*time.Millisecond) {
		t.Error("the test process is reported gone")
	}
	if time.Since(start) < 90*time.Millisecond {
		t.Error("did not wait")
	}
}
