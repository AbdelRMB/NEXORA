package git

import (
	"context"
	"fmt"
	"strconv"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// Version is a git version number.
type Version struct {
	Major, Minor, Patch int
}

// MinVersion is the oldest supported git: porcelain v2 and
// --no-optional-locks are stable from it.
var MinVersion = Version{Major: 2, Minor: 30}

func (v Version) String() string { return fmt.Sprintf("%d.%d.%d", v.Major, v.Minor, v.Patch) }

// AtLeast reports whether v is o or newer.
func (v Version) AtLeast(o Version) bool {
	if v.Major != o.Major {
		return v.Major > o.Major
	}
	if v.Minor != o.Minor {
		return v.Minor > o.Minor
	}
	return v.Patch >= o.Patch
}

// ParseVersion reads the output of "git --version", such as
// "git version 2.52.0.windows.1" or "git version 2.39.5 (Apple Git-154)".
func ParseVersion(output string) (Version, bool) {
	rest, ok := strings.CutPrefix(strings.TrimSpace(output), "git version ")
	if !ok {
		return Version{}, false
	}
	rest, _, _ = strings.Cut(rest, " ")
	parts := strings.Split(rest, ".")
	if len(parts) < 2 {
		return Version{}, false
	}
	var numbers [3]int
	for i := 0; i < 3 && i < len(parts); i++ {
		n, err := strconv.Atoi(parts[i])
		if err != nil || n < 0 {
			if i == 2 {
				break // "2.45.rc1"
			}
			return Version{}, false
		}
		numbers[i] = n
	}
	return Version{Major: numbers[0], Minor: numbers[1], Patch: numbers[2]}, true
}

// Info describes the git installation used by the application.
type Info struct {
	Path    string
	Version Version
}

// Detect finds git and checks its version. The result is cached until
// Reset. It returns GIT_NOT_INSTALLED or GIT_VERSION_UNSUPPORTED when git
// cannot be used.
func (g *Git) Detect(ctx context.Context) (Info, error) {
	g.mu.Lock()
	cached := g.detected
	g.mu.Unlock()
	if cached != nil {
		return *cached, nil
	}

	minimum := MinVersion.String()
	g.mu.Lock()
	program := g.program
	g.mu.Unlock()
	path, err := g.runner.LookPath(program)
	if err != nil {
		if core.CodeOf(err) == core.CodeProcessNotFound {
			return Info{}, core.E(core.CodeGitNotInstalled, err, "minimum", minimum)
		}
		return Info{}, err
	}
	res, err := g.runner.Run(ctx, process.Cmd{
		Program: path, Args: []string{"--version"},
		Env: environment(opRead), Timeout: readTimeout, Category: ProcessCategory,
	})
	if err != nil {
		return Info{}, err
	}
	version, ok := ParseVersion(res.Stdout)
	if !ok {
		return Info{}, core.E(core.CodeGitNotInstalled, fmt.Errorf("unexpected version output %q", res.Stdout),
			"minimum", minimum)
	}
	if !version.AtLeast(MinVersion) {
		return Info{}, core.E(core.CodeGitVersionUnsupported, nil, "version", version.String(), "minimum", minimum)
	}
	info := Info{Path: path, Version: version}
	g.mu.Lock()
	g.detected = &info
	g.mu.Unlock()
	return info, nil
}
