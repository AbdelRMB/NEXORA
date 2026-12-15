package remoteurl

import (
	"errors"
	"net/url"
	"strings"
	"testing"
)

func TestParse(t *testing.T) {
	tests := []struct {
		in        string
		provider  Provider
		key       string
		sanitized string // empty: same as in
		github    bool
	}{
		// GitHub, every form.
		{"https://github.com/Owner/Repo.git", ProviderGitHub, "github.com/owner/repo", "", true},
		{"https://github.com/owner/repo", ProviderGitHub, "github.com/owner/repo", "", true},
		{"https://github.com/owner/repo/", ProviderGitHub, "github.com/owner/repo", "", true},
		{"https://github.com/owner/repo.git/", ProviderGitHub, "github.com/owner/repo", "", true},
		{"https://www.github.com/owner/repo", ProviderGitHub, "github.com/owner/repo", "", true},
		{"https://GitHub.com/owner/repo", ProviderGitHub, "github.com/owner/repo", "https://GitHub.com/owner/repo", true},
		{"http://github.com/owner/repo", ProviderGitHub, "github.com/owner/repo", "", true},
		{"git://github.com/owner/repo.git", ProviderGitHub, "github.com/owner/repo", "", true},
		{"https://user@github.com/owner/repo.git", ProviderGitHub, "github.com/owner/repo", "https://github.com/owner/repo.git", true},
		{"https://ghp_secret123@github.com/owner/repo", ProviderGitHub, "github.com/owner/repo", "https://github.com/owner/repo", true},
		{"https://user:pass@github.com/owner/repo", ProviderGitHub, "github.com/owner/repo", "https://github.com/owner/repo", true},
		{"https://github.com:443/owner/repo", ProviderGitHub, "github.com/owner/repo", "", true},
		{"git@github.com:owner/repo.git", ProviderGitHub, "github.com/owner/repo", "", true},
		{"git@github.com:owner/repo", ProviderGitHub, "github.com/owner/repo", "", true},
		{"anyone@github.com:owner/repo.git", ProviderGitHub, "github.com/owner/repo", "", true},
		{"github.com:owner/repo.git", ProviderGitHub, "github.com/owner/repo", "", true},
		{"ssh://git@github.com/owner/repo.git", ProviderGitHub, "github.com/owner/repo", "", true},
		{"ssh://git@ssh.github.com:443/owner/repo.git", ProviderGitHub, "github.com/owner/repo", "", true},
		{"ssh://git:secret@github.com/owner/repo", ProviderGitHub, "github.com/owner/repo", "ssh://git@github.com/owner/repo", true},
		{"git+ssh://git@github.com/owner/repo", ProviderGitHub, "github.com/owner/repo", "", true},
		{"ssh+git://git@github.com/owner/repo", ProviderGitHub, "github.com/owner/repo", "", true},
		{"  https://github.com/owner/repo  ", ProviderGitHub, "github.com/owner/repo", "https://github.com/owner/repo", true},
		{"https://github.com/owner/repo.name.git", ProviderGitHub, "github.com/owner/repo.name", "", true},
		{"https://github.com/owner/repo/tree/main", ProviderGitHub, "", "", false},
		{"https://github.com/owner", ProviderGitHub, "", "", false},
		// GitHub Enterprise: recognised, not supported.
		{"https://acme.ghe.com/team/app.git", ProviderGitHub, "acme.ghe.com/team/app", "", false},
		{"git@acme.ghe.com:team/app.git", ProviderGitHub, "acme.ghe.com/team/app", "", false},
		// Other forges.
		{"https://gitlab.com/group/sub/project.git", ProviderGitLab, "gitlab.com/group/sub/project", "", false},
		{"git@gitlab.com:group/project.git", ProviderGitLab, "gitlab.com/group/project", "", false},
		{"https://bitbucket.org/team/repo.git", ProviderBitbucket, "bitbucket.org/team/repo", "", false},
		{"git@bitbucket.org:team/repo.git", ProviderBitbucket, "bitbucket.org/team/repo", "", false},
		{"https://dev.azure.com/org/project/_git/repo", ProviderAzure, "dev.azure.com/org/project/repo", "", false},
		{"https://org@dev.azure.com/org/project/_git/repo", ProviderAzure, "dev.azure.com/org/project/repo", "https://dev.azure.com/org/project/_git/repo", false},
		{"git@ssh.dev.azure.com:v3/org/project/repo", ProviderAzure, "ssh.dev.azure.com/org/project/repo", "", false},
		{"https://org.visualstudio.com/project/_git/repo", ProviderAzure, "org.visualstudio.com/project/repo", "", false},
		{"https://git.example.com/team/repo.git", ProviderOther, "git.example.com/team/repo", "", false},
		{"ssh://git@192.168.1.10:2222/srv/repo.git", ProviderOther, "192.168.1.10/srv/repo", "", false},
		{"git@internal-host:repo.git", ProviderOther, "", "", false},
		// Local paths.
		{"/srv/git/repo.git", ProviderLocal, "", "", false},
		{"../other", ProviderLocal, "", "", false},
		{`C:\repos\app`, ProviderLocal, "", "", false},
		{"C:/repos/app", ProviderLocal, "", "", false},
		{`\\server\share\repo`, ProviderLocal, "", "", false},
		{"file:///srv/repo", ProviderLocal, "", "", false},
		{"repo", ProviderLocal, "", "", false},
	}
	for _, tt := range tests {
		t.Run(tt.in, func(t *testing.T) {
			r, err := Parse(tt.in)
			if err != nil {
				t.Fatal(err)
			}
			if r.Provider != tt.provider || r.Key() != tt.key || r.IsGitHub() != tt.github {
				t.Errorf("got provider %s key %q github %v", r.Provider, r.Key(), r.IsGitHub())
			}
			want := tt.sanitized
			if want == "" {
				want = strings.TrimSpace(tt.in)
			}
			if r.Sanitized != want {
				t.Errorf("sanitized = %q, want %q", r.Sanitized, want)
			}
		})
	}
}

func TestDisplayCaseIsKept(t *testing.T) {
	r, err := Parse("git@github.com:AbdelRMB/NEXORA.git")
	if err != nil {
		t.Fatal(err)
	}
	if r.Owner != "AbdelRMB" || r.Name != "NEXORA" || r.Key() != "github.com/abdelrmb/nexora" {
		t.Errorf("got %+v", r)
	}
}

func TestParseInvalid(t *testing.T) {
	for _, in := range []string{
		"",
		"   ",
		"https://",
		"https:///owner/repo",
		"javascript://github.com/x",
		"https://github.com/owner/repo\x00",
		"https://exa mple.com/repo",
		"git@:repo",
		"git@host:",
		"host/x:repo",
		"git@bad_host!:repo",
		"https://" + strings.Repeat("a", 3000) + "/x",
	} {
		if _, err := Parse(in); !errors.Is(err, ErrInvalid) {
			t.Errorf("Parse(%q) error = %v", in, err)
		}
	}
}

func FuzzParse(f *testing.F) {
	for _, s := range []string{
		"https://user:pass@github.com/o/r.git", "git@github.com:o/r", "ssh://git@ssh.github.com:443/o/r",
		`C:\x`, "file:///x", "https://dev.azure.com/o/p/_git/r",
	} {
		f.Add(s)
	}
	f.Fuzz(func(t *testing.T, in string) {
		r, err := Parse(in)
		if err != nil {
			return
		}
		// Credentials never survive in the sanitized URL of an HTTP remote.
		if u, err := url.Parse(r.Sanitized); err == nil && r.Provider != ProviderLocal &&
			strings.HasPrefix(strings.ToLower(u.Scheme), "http") && u.User != nil {
			t.Fatalf("credentials kept in %q", r.Sanitized)
		}
		if r.IsGitHub() && (strings.Contains(r.Owner, "/") || r.Name == "") {
			t.Fatalf("invalid GitHub identity %+v", r)
		}
	})
}
