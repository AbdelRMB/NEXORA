package config

import (
	"errors"
	"slices"
	"testing"
)

const sample = "\uFEFF# comment\n" +
	"[core]\n" +
	"\trepositoryformatversion = 0\n" +
	"\tbare = false ; trailing comment\n" +
	"\tFileMode\n" +
	"[remote \"origin\"]\n" +
	"\turl = git@github.com:Owner/Repo.git\n" +
	"\tfetch = +refs/heads/*:refs/remotes/origin/*\n" +
	"[Remote \"Up Stream\"]\n" +
	"\turl = \"https://example.com/a b\"   # quoted with a space\n" +
	"[branch \"main\"]\n" +
	"\tremote = origin\n" +
	"\tmerge = refs/heads/main\n" +
	"[url \"https://github.com/\"]\n" +
	"\tinsteadOf = gh:\n" +
	"[remote \"short\"]\n" +
	"\turl = gh:owner/short\n" +
	"[remote \"empty\"]\n" +
	"\tfetch = x\n" +
	"[alias]\n" +
	"\tlg = log \\\n  --oneline\n" +
	"\tq = \"a\\\"b\\\\c\\td\"\n" +
	"[section.Sub]\n" +
	"\tkey = old style\n"

func TestParse(t *testing.T) {
	c, err := Parse([]byte(sample))
	if err != nil {
		t.Fatal(err)
	}
	tests := []struct{ section, sub, key, want string }{
		{"core", "", "bare", "false"},
		{"CORE", "", "filemode", "true"},
		{"remote", "Up Stream", "url", "https://example.com/a b"},
		{"alias", "", "lg", "log   --oneline"},
		{"alias", "", "q", "a\"b\\c\td"},
		{"section", "sub", "key", "old style"},
	}
	for _, tt := range tests {
		if got, ok := c.Get(tt.section, tt.sub, tt.key); !ok || got != tt.want {
			t.Errorf("Get(%s, %q, %s) = %q, %v; want %q", tt.section, tt.sub, tt.key, got, ok, tt.want)
		}
	}
	if c.IsBare() || c.HasIncludes() {
		t.Error("bare or includes reported")
	}

	remotes := c.Remotes()
	names := make([]string, 0, len(remotes))
	for _, r := range remotes {
		names = append(names, r.Name)
	}
	if !slices.Equal(names, []string{"origin", "Up Stream", "short"}) {
		t.Fatalf("remotes = %v", names)
	}
	if remotes[2].URLs[0] != "https://github.com/owner/short" {
		t.Errorf("insteadOf not applied: %v", remotes[2].URLs)
	}
	if b := c.Branches(); len(b) != 1 || b[0].Remote != "origin" || b[0].Merge != "refs/heads/main" {
		t.Errorf("branches = %+v", b)
	}
}

func TestRewriteLongestPrefixAndPush(t *testing.T) {
	c, err := Parse([]byte(`[url "https://a/"]
	insteadOf = x:
[url "https://b/"]
	insteadOf = x:long/
[url "ssh://push/"]
	pushInsteadOf = https://a/
[remote "o"]
	url = x:long/repo
	url = x:other
`))
	if err != nil {
		t.Fatal(err)
	}
	r := c.Remotes()[0]
	if !slices.Equal(r.URLs, []string{"https://b/repo", "https://a/other"}) {
		t.Errorf("urls = %v", r.URLs)
	}
	// pushInsteadOf applies to the original URL, not to the rewritten one.
	if len(r.PushURLs) != 0 {
		t.Errorf("push urls = %v", r.PushURLs)
	}
}

func TestIncludesAndBare(t *testing.T) {
	c, err := Parse([]byte("[core]\nbare = yes\n[includeIf \"gitdir:~/work/\"]\npath = ~/.work\n"))
	if err != nil {
		t.Fatal(err)
	}
	if !c.IsBare() || !c.HasIncludes() {
		t.Error("expected bare and includes")
	}
}

func TestParseErrors(t *testing.T) {
	for _, src := range []string{
		"key = value\n",          // outside a section
		"[core\n",                // unterminated header
		"[remote \"o]\n",         // unterminated subsection
		"[core]\nkey = \"open\n", // unterminated quote
		"[core]\nkey = bad\\q\n", // invalid escape
		"[core]\n9key = 1\n",     // key starting with a digit
		"[core]\nkey value\n",    // missing =
		"[]\n",                   // empty section
		"[core]\n@\n",            // unexpected character
	} {
		if _, err := Parse([]byte(src)); !errors.Is(err, ErrSyntax) {
			t.Errorf("Parse(%q) error = %v", src, err)
		}
	}
}

func TestParseHead(t *testing.T) {
	sha := "0123456789abcdef0123456789abcdef01234567"
	tests := []struct {
		in   string
		want Head
		ok   bool
	}{
		{"ref: refs/heads/main\n", Head{Branch: "main", Ref: "refs/heads/main"}, true},
		{"ref: refs/heads/feat/x", Head{Branch: "feat/x", Ref: "refs/heads/feat/x"}, true},
		{"ref: refs/remotes/o/x", Head{Ref: "refs/remotes/o/x"}, true},
		{sha + "\n", Head{Commit: sha, Detached: true}, true},
		{"ref:", Head{}, false},
		{"garbage", Head{}, false},
		{sha[:39], Head{}, false},
	}
	for _, tt := range tests {
		got, ok := ParseHead([]byte(tt.in))
		if ok != tt.ok || got != tt.want {
			t.Errorf("ParseHead(%q) = %+v, %v", tt.in, got, ok)
		}
	}
}

func TestParseGitFile(t *testing.T) {
	if dir, ok := ParseGitFile([]byte("gitdir: ../.git/modules/lib\n")); !ok || dir != "../.git/modules/lib" {
		t.Errorf("got %q, %v", dir, ok)
	}
	if _, ok := ParseGitFile([]byte("nope")); ok {
		t.Error("accepted invalid file")
	}
}

func FuzzParse(f *testing.F) {
	f.Add([]byte(sample))
	f.Add([]byte("[a \"b\\\"c\"]\nk = \"v\\n\" ; c\n"))
	f.Fuzz(func(t *testing.T, data []byte) {
		c, err := Parse(data)
		if err != nil {
			return
		}
		for _, e := range c.Entries {
			if e.Section == "" || e.Key == "" {
				t.Fatalf("empty section or key in %+v", e)
			}
		}
		_ = c.Remotes()
		_ = c.Branches()
	})
}
