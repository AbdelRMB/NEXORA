package git

import (
	"errors"
	"slices"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

func TestValidateRef(t *testing.T) {
	valid := []string{"main", "feat/login", "release-1.2", "v1.0.0", "user/é", "a.b", "HEAD"}
	invalid := []string{
		"", "@", "-f", "--force", "/main", "main/", "a..b", "a//b", "a@{1}", "a b", "a~1", "a^", "a:b",
		"a?", "a*", "a[", `a\b`, "a.", ".hidden", "feat/.x", "x.lock", "feat/x.lock/y", "a\x00b", "a\tb",
		"a\x7fb", strings.Repeat("a", 1025),
	}
	for _, name := range valid {
		if err := ValidateRef(name); err != nil {
			t.Errorf("ValidateRef(%q) = %v, want nil", name, err)
		}
	}
	for _, name := range invalid {
		if core.CodeOf(ValidateRef(name)) != core.CodeGitRefInvalid {
			t.Errorf("ValidateRef(%q) accepted", name)
		}
	}
}

func FuzzValidateRef(f *testing.F) {
	for _, s := range []string{"main", "-x", "a..b", "feat/x.lock"} {
		f.Add(s)
	}
	f.Fuzz(func(t *testing.T, name string) {
		if ValidateRef(name) == nil && (strings.HasPrefix(name, "-") || strings.ContainsAny(name, " \x00\n")) {
			t.Fatalf("accepted %q", name)
		}
	})
}

func TestParseVersion(t *testing.T) {
	tests := []struct {
		in   string
		want Version
		ok   bool
	}{
		{"git version 2.52.0.windows.1\n", Version{2, 52, 0}, true},
		{"git version 2.39.5 (Apple Git-154)", Version{2, 39, 5}, true},
		{"git version 2.30", Version{2, 30, 0}, true},
		{"git version 2.45.rc1", Version{2, 45, 0}, true},
		{"git version x.1", Version{}, false},
		{"hello", Version{}, false},
	}
	for _, tt := range tests {
		got, ok := ParseVersion(tt.in)
		if got != tt.want || ok != tt.ok {
			t.Errorf("ParseVersion(%q) = %v, %v; want %v, %v", tt.in, got, ok, tt.want, tt.ok)
		}
	}
	if (Version{2, 29, 9}).AtLeast(MinVersion) || !(Version{2, 30, 0}).AtLeast(MinVersion) ||
		!(Version{3, 0, 0}).AtLeast(MinVersion) {
		t.Error("AtLeast is wrong")
	}
}

func TestArgv(t *testing.T) {
	read := argv(command{kind: opRead, args: []string{"status"}, paths: []string{"-weird name"}}, `C:\repo`)
	want := []string{
		"--no-pager", "-c", "core.quotepath=false", "-c", "color.ui=false", "--no-optional-locks",
		"-C", `C:\repo`, "status", "--", "-weird name",
	}
	if !slices.Equal(read, want) {
		t.Errorf("argv = %q, want %q", read, want)
	}
	write := argv(command{kind: opWrite, args: []string{"add"}}, "")
	if slices.Contains(write, "--no-optional-locks") || slices.Contains(write, "-C") || slices.Contains(write, "--") {
		t.Errorf("write argv = %q", write)
	}
	if env := environment(opRead); env["GIT_TERMINAL_PROMPT"] != "0" || env["LC_ALL"] != "C" ||
		env["GCM_INTERACTIVE"] != "never" || env["GIT_OPTIONAL_LOCKS"] != "0" {
		t.Errorf("read env = %v", env)
	}
	if env := environment(opNetwork); env["GCM_INTERACTIVE"] != "auto" || env["GIT_OPTIONAL_LOCKS"] != "" {
		t.Errorf("network env = %v", env)
	}
	if timeout(opNetwork) <= timeout(opRead) {
		t.Error("network timeout must be longer")
	}
}

func TestClassify(t *testing.T) {
	failed := core.E(core.CodeProcessFailed, errors.New("exit status 128"), "program", "git")
	tests := []struct {
		stderr string
		want   core.ErrorCode
	}{
		{"fatal: not a git repository (or any of the parent directories): .git", core.CodeGitNotARepo},
		{"fatal: detected dubious ownership in repository at 'D:/x'", core.CodeGitDubiousOwnership},
		{"fatal: Unable to create 'C:/r/.git/index.lock': File exists.", core.CodeGitLocked},
		{"error: you need to resolve your current index first", core.CodeGitConflict},
		{"git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository.", core.CodeGitAuthRequired},
		{"fatal: could not read Username for 'https://github.com': terminal prompts disabled", core.CodeGitAuthRequired},
		{" ! [rejected]        main -> main (fetch first)", core.CodeGitNonFastForward},
		{"fatal: unable to access 'https://github.com/x/': Could not resolve host: github.com", core.CodeGitNetwork},
		{"error: Your local changes to the following files would be overwritten by checkout:", core.CodeGitDirty},
		{"Author identity unknown\n\n*** Please tell me who you are.", core.CodeGitIdentityMissing},
		{"fatal: The current branch topic has no upstream branch.", core.CodeGitNoUpstream},
		{"fatal: Not possible to fast-forward, aborting.", core.CodeGitDiverged},
		{"fatal: something else", core.CodeGitFailed},
	}
	for _, tt := range tests {
		if got := core.CodeOf(classify(failed, process.Result{Stderr: tt.stderr})); got != tt.want {
			t.Errorf("classify(%q) = %s, want %s", tt.stderr, got, tt.want)
		}
	}
	if got := core.CodeOf(classify(failed, process.Result{Stdout: "On branch main\nnothing to commit, working tree clean"})); got != core.CodeGitNothingToCommit {
		t.Errorf("nothing to commit = %s", got)
	}
	err := classify(failed, process.Result{Stderr: "fatal: unable to access 'https://me:s3cret-value@github.com/x/': 403"})
	if out := core.AsAppError(err).Params["output"]; strings.Contains(out, "s3cret-value") || !strings.Contains(out, "https://***@github.com") {
		t.Errorf("output = %q", out)
	}
	timeout := core.E(core.CodeProcessTimeout, nil)
	if got := core.CodeOf(classify(timeout, process.Result{Stderr: "not a git repository"})); got != core.CodeProcessTimeout {
		t.Errorf("timeout classified as %s", got)
	}
}
