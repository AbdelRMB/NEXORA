package process

import (
	"context"
	"os"
	"runtime"
	"testing"
	"time"
)

func TestDescendants(t *testing.T) {
	if runtime.GOOS != "windows" {
		t.Skip("Windows only")
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	r := NewRunner(nil)
	done := make(chan struct{})
	go func() {
		defer close(done)
		// A child that waits: ping keeps running for a few seconds.
		_, _ = r.Run(ctx, Cmd{Program: "ping", Args: []string{"-n", "5", "127.0.0.1"}, Timeout: 10 * time.Second})
	}()
	var found bool
	for range 50 {
		list, err := Descendants(os.Getpid())
		if err != nil {
			t.Fatal(err)
		}
		for _, p := range list {
			if lower(p.Name) == "ping.exe" {
				found = true
			}
		}
		if found {
			break
		}
		time.Sleep(50 * time.Millisecond)
	}
	cancel()
	<-done
	if !found {
		t.Fatal("ping.exe not found among the descendants")
	}
	if list, _ := Descendants(0); list != nil {
		t.Fatal("pid 0 has descendants")
	}
}
