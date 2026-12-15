// Package remoteurl parses Git remote URLs and recognises GitHub
// repositories, without any network access.
package remoteurl

import (
	"errors"
	"net"
	"net/url"
	"strings"
)

// Provider is the hosting service of a remote.
type Provider string

// Providers.
const (
	ProviderGitHub    Provider = "github"
	ProviderGitLab    Provider = "gitlab"
	ProviderBitbucket Provider = "bitbucket"
	ProviderAzure     Provider = "azure"
	ProviderOther     Provider = "other" // self-hosted or unknown forge
	ProviderLocal     Provider = "local" // a path on this machine
)

// Remote is a parsed remote URL.
type Remote struct {
	Provider Provider
	// Enterprise marks a GitHub Enterprise host (*.ghe.com): recognised but
	// not supported in version 1.
	Enterprise bool
	Host       string // lower-case, without port ("github.com")
	Owner      string // as written ("AbdelRMB"); "group/subgroup" on GitLab
	Name       string // without ".git"
	// Sanitized is the URL without any password or token. SSH user names
	// ("git@") are kept: they are not secrets.
	Sanitized string
}

// Key identifies the repository whatever the URL form: "host/owner/name"
// in lower case. It is empty when owner or name is unknown.
func (r Remote) Key() string {
	if r.Owner == "" || r.Name == "" {
		return ""
	}
	return strings.ToLower(r.Host + "/" + r.Owner + "/" + r.Name)
}

// IsGitHub reports whether the remote is a repository on github.com.
func (r Remote) IsGitHub() bool {
	return r.Provider == ProviderGitHub && !r.Enterprise && r.Owner != "" && r.Name != ""
}

// ErrInvalid is returned for a string that is not a remote URL.
var ErrInvalid = errors.New("invalid remote URL")

const maxLength = 2048

// Parse parses a remote URL in any form Git accepts: scheme URLs (https,
// http, git, ssh, git+ssh), scp-like "user@host:path" and local paths.
func Parse(raw string) (Remote, error) {
	raw = strings.TrimSpace(raw)
	if raw == "" || len(raw) > maxLength || strings.ContainsFunc(raw, isControl) {
		return Remote{}, ErrInvalid
	}
	if isLocal(raw) {
		return Remote{Provider: ProviderLocal, Sanitized: raw}, nil
	}
	if scheme, _, found := strings.Cut(raw, "://"); found && !strings.ContainsAny(scheme, "/@:") {
		return parseURL(raw)
	}
	return parseSCP(raw)
}

func isControl(r rune) bool { return r < 0x20 || r == 0x7f }

// isLocal recognises paths: "/srv/repo", "./repo", "C:\repo", "C:/repo",
// "\\server\share", "file://…".
func isLocal(raw string) bool {
	switch {
	case strings.HasPrefix(strings.ToLower(raw), "file://"),
		strings.HasPrefix(raw, "/"), strings.HasPrefix(raw, "."),
		strings.HasPrefix(raw, `\`), strings.HasPrefix(raw, "~"):
		return true
	case len(raw) >= 2 && raw[1] == ':' && isLetter(raw[0]) && (len(raw) == 2 || raw[2] == '\\' || raw[2] == '/'):
		return true
	}
	// A path without colon is local ("repo", "../x"); "host:path" is not.
	return !strings.Contains(raw, ":")
}

func isLetter(c byte) bool { return c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' }

func parseURL(raw string) (Remote, error) {
	u, err := url.Parse(raw)
	if err != nil || u.Host == "" {
		return Remote{}, ErrInvalid
	}
	switch strings.ToLower(u.Scheme) {
	case "https", "http", "git", "ssh", "git+ssh", "ssh+git", "ftp", "ftps":
	default:
		return Remote{}, ErrInvalid
	}
	host := strings.ToLower(u.Hostname())
	if !validHost(host) {
		return Remote{}, ErrInvalid
	}
	scheme := strings.ToLower(u.Scheme)
	if u.User != nil {
		// HTTP credentials ("https://token@host") are never kept. The user
		// of an SSH URL is not a secret, its password would be.
		if strings.HasPrefix(scheme, "http") || strings.HasPrefix(scheme, "ftp") {
			u.User = nil
		} else {
			u.User = url.User(u.User.Username())
		}
	}
	r := classify(host, u.Path)
	r.Sanitized = u.String()
	return r, nil
}

// parseSCP parses "[user@]host:path".
func parseSCP(raw string) (Remote, error) {
	hostPart, path, found := strings.Cut(raw, ":")
	if !found || path == "" {
		return Remote{}, ErrInvalid
	}
	user := ""
	if at := strings.LastIndex(hostPart, "@"); at >= 0 {
		user, hostPart = hostPart[:at], hostPart[at+1:]
		if strings.Contains(user, ":") { // never keep a password
			return Remote{}, ErrInvalid
		}
	}
	host := strings.ToLower(strings.Trim(hostPart, "[]"))
	if !validHost(host) || strings.Contains(hostPart, "/") {
		return Remote{}, ErrInvalid
	}
	r := classify(host, path)
	r.Sanitized = raw
	return r, nil
}

func validHost(host string) bool {
	if host == "" || len(host) > 253 {
		return false
	}
	if net.ParseIP(host) != nil {
		return true
	}
	for _, label := range strings.Split(host, ".") {
		if label == "" || len(label) > 63 {
			return false
		}
		for _, c := range label {
			valid := c == '-' || c == '_' || c >= 'a' && c <= 'z' || c >= '0' && c <= '9'
			if !valid {
				return false
			}
		}
	}
	return true
}

// classify finds the provider, owner and name from the host and path.
func classify(host, path string) Remote {
	segments := splitPath(path)
	r := Remote{Provider: ProviderOther, Host: host}
	switch {
	case host == "github.com" || host == "www.github.com" || host == "ssh.github.com":
		r.Provider, r.Host = ProviderGitHub, "github.com"
		if len(segments) == 2 {
			r.Owner, r.Name = segments[0], segments[1]
		}
		return r
	case strings.HasSuffix(host, ".ghe.com"):
		r.Provider, r.Enterprise = ProviderGitHub, true
		if len(segments) == 2 {
			r.Owner, r.Name = segments[0], segments[1]
		}
		return r
	case host == "gitlab.com" || host == "www.gitlab.com" || host == "altssh.gitlab.com":
		r.Provider, r.Host = ProviderGitLab, "gitlab.com"
	case host == "bitbucket.org" || host == "www.bitbucket.org" || host == "altssh.bitbucket.org":
		r.Provider, r.Host = ProviderBitbucket, "bitbucket.org"
	case host == "dev.azure.com" || host == "ssh.dev.azure.com" ||
		host == "vs-ssh.visualstudio.com" || strings.HasSuffix(host, ".visualstudio.com"):
		r.Provider = ProviderAzure
		segments = azureSegments(segments)
	}
	if len(segments) >= 2 {
		r.Owner = strings.Join(segments[:len(segments)-1], "/")
		r.Name = segments[len(segments)-1]
	}
	return r
}

func splitPath(path string) []string {
	var segments []string
	for _, s := range strings.Split(strings.Trim(path, "/"), "/") {
		if s != "" {
			segments = append(segments, s)
		}
	}
	if n := len(segments); n > 0 {
		last := strings.TrimSuffix(segments[n-1], ".git")
		if last == "" {
			return nil
		}
		segments[n-1] = last
	}
	return segments
}

// azureSegments removes the "_git" and "v3" markers of Azure DevOps URLs:
// dev.azure.com/org/project/_git/repo, ssh.dev.azure.com:v3/org/project/repo.
func azureSegments(segments []string) []string {
	out := make([]string, 0, len(segments))
	for i, s := range segments {
		if s == "_git" || (i == 0 && s == "v3") {
			continue
		}
		out = append(out, s)
	}
	return out
}
