package git

import (
	"context"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// Risk R-02: a Git command must never wait for credentials typed in a
// terminal. Against a server that asks for them, a network command fails
// at once with GIT_AUTH_REQUIRED, even when an askpass program is set.
func TestNetworkCommandNeverWaitsForCredentials(t *testing.T) {
	g := newRealGit(t)
	// An inherited askpass program that would wait (VS Code sets one in
	// its terminals) must not be run.
	askpass := filepath.Join(t.TempDir(), "askpass.sh")
	if err := os.WriteFile(askpass, []byte("#!/bin/sh\nsleep 30\necho secret\n"), 0o700); err != nil { //nolint:gosec // test script
		t.Fatal(err)
	}
	t.Setenv("GIT_ASKPASS", askpass)
	t.Setenv("SSH_ASKPASS", askpass)
	var requests int
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		requests++
		w.Header().Set("WWW-Authenticate", `Basic realm="test"`)
		w.WriteHeader(http.StatusUnauthorized)
	}))
	defer server.Close()

	start := time.Now()
	_, err := g.run(context.Background(), command{kind: opNetwork, args: []string{"ls-remote", server.URL + "/owner/private.git"}})
	elapsed := time.Since(start)
	if core.CodeOf(err) != core.CodeGitAuthRequired {
		t.Errorf("err = %v, want GIT_AUTH_REQUIRED", err)
	}
	if requests == 0 {
		t.Error("the server was not asked")
	}
	if elapsed > 10*time.Second {
		t.Errorf("git waited %v", elapsed)
	}
	t.Logf("refused in %v", elapsed)
}
