package config

import (
	"strings"
)

// Remote is a [remote "name"] section, with url.<base>.insteadOf and
// pushInsteadOf already applied.
type Remote struct {
	Name     string
	URLs     []string // fetch URLs
	PushURLs []string // empty when pushes go to URLs
	Fetch    []string // refspecs
}

// Branch is a [branch "name"] section.
type Branch struct {
	Name   string
	Remote string
	Merge  string
}

// Remotes returns the remotes that have at least one URL.
func (c *Config) Remotes() []Remote {
	var remotes []Remote
	for _, name := range c.Subsections("remote") {
		if name == "" {
			continue
		}
		r := Remote{Name: name, Fetch: c.GetAll("remote", name, "fetch")}
		for _, u := range c.GetAll("remote", name, "url") {
			r.URLs = append(r.URLs, c.rewrite(u, "insteadof"))
		}
		if len(r.URLs) == 0 {
			continue
		}
		for _, u := range c.GetAll("remote", name, "pushurl") {
			r.PushURLs = append(r.PushURLs, c.rewrite(u, "insteadof"))
		}
		if len(r.PushURLs) == 0 && c.hasRewrite("pushinsteadof") {
			for _, u := range c.GetAll("remote", name, "url") {
				if rewritten := c.rewrite(u, "pushinsteadof"); rewritten != u {
					r.PushURLs = append(r.PushURLs, rewritten)
				}
			}
		}
		remotes = append(remotes, r)
	}
	return remotes
}

// Branches returns the [branch "name"] sections.
func (c *Config) Branches() []Branch {
	var branches []Branch
	for _, name := range c.Subsections("branch") {
		if name == "" {
			continue
		}
		b := Branch{Name: name}
		b.Remote, _ = c.Get("branch", name, "remote")
		b.Merge, _ = c.Get("branch", name, "merge")
		branches = append(branches, b)
	}
	return branches
}

func (c *Config) hasRewrite(key string) bool {
	for _, e := range c.Entries {
		if e.Section == "url" && e.Key == key {
			return true
		}
	}
	return false
}

// rewrite applies the longest matching url.<base>.<key> prefix, as Git does.
func (c *Config) rewrite(u, key string) string {
	best, base := "", ""
	for _, e := range c.Entries {
		if e.Section != "url" || e.Key != key || e.Value == "" {
			continue
		}
		if strings.HasPrefix(u, e.Value) && len(e.Value) > len(best) {
			best, base = e.Value, e.Subsection
		}
	}
	if best == "" {
		return u
	}
	return base + strings.TrimPrefix(u, best)
}
