// Package pathguard validates and normalises filesystem paths received from
// outside the process (frontend, plugins, configuration).
//
// Every path that reaches a filesystem operation must go through Clean (for
// syntax) and, when it must stay inside a known folder, through a Guard
// (which also resolves links so that a symlink or junction cannot escape).
package pathguard

import (
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"runtime"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// MaxLength is the longest accepted path, in bytes.
const MaxLength = 32_767

var windowsReserved = map[string]struct{}{
	"CON": {}, "PRN": {}, "AUX": {}, "NUL": {}, "CONIN$": {}, "CONOUT$": {},
	"COM0": {}, "COM1": {}, "COM2": {}, "COM3": {}, "COM4": {}, "COM5": {}, "COM6": {}, "COM7": {}, "COM8": {}, "COM9": {},
	"LPT0": {}, "LPT1": {}, "LPT2": {}, "LPT3": {}, "LPT4": {}, "LPT5": {}, "LPT6": {}, "LPT7": {}, "LPT8": {}, "LPT9": {},
	"COM¹": {}, "COM²": {}, "COM³": {}, "LPT¹": {}, "LPT²": {}, "LPT³": {},
}

func invalid(p, reason string) error {
	return core.E(core.CodePathInvalid, errors.New(reason), "path", p)
}

// Clean checks that p is a syntactically safe absolute path and returns it
// cleaned. It does not touch the filesystem.
//
// Rejected: empty or relative paths, NUL bytes, paths longer than MaxLength
// and, on Windows, device paths (\\.\, \\?\, reserved names such as CON or
// COM1) and NTFS alternate data streams (file:stream).
func Clean(p string) (string, error) {
	return clean(p, runtime.GOOS == "windows")
}

func clean(p string, windows bool) (string, error) {
	switch {
	case p == "":
		return "", invalid(p, "empty path")
	case strings.ContainsRune(p, 0):
		return "", invalid(p, "NUL byte")
	case len(p) > MaxLength:
		return "", core.E(core.CodePathTooLong, nil, "path", p[:64]+"…")
	}
	if windows {
		if err := checkWindows(p); err != nil {
			return "", err
		}
	}
	if !filepath.IsAbs(p) {
		return "", invalid(p, "relative path")
	}
	return filepath.Clean(p), nil
}

func checkWindows(p string) error {
	slashed := strings.ReplaceAll(p, "/", `\`)
	if strings.HasPrefix(slashed, `\\.\`) || strings.HasPrefix(slashed, `\\?\`) || strings.HasPrefix(slashed, `\??\`) {
		return invalid(p, "device namespace")
	}
	rest := slashed
	if len(rest) >= 2 && rest[1] == ':' {
		rest = rest[2:]
	}
	for part := range strings.SplitSeq(rest, `\`) {
		if part == "" {
			continue
		}
		if strings.ContainsAny(part, `:*?"<>|`) {
			return invalid(p, "forbidden character or alternate data stream")
		}
		base, _, _ := strings.Cut(part, ".")
		if _, reserved := windowsReserved[strings.ToUpper(strings.TrimRight(base, " "))]; reserved {
			return invalid(p, "reserved device name")
		}
		if strings.HasSuffix(part, " ") || (strings.HasSuffix(part, ".") && part != "." && part != "..") {
			return invalid(p, "trailing space or dot")
		}
	}
	return nil
}

// Key returns the comparison key of a cleaned absolute path: on Windows and
// macOS, whose filesystems are case-insensitive by default, it is lower-cased
// with a single separator style. Two paths with the same key designate the
// same location (links aside).
func Key(p string) string {
	return key(p, runtime.GOOS)
}

func key(p, goos string) string {
	switch goos {
	case "windows":
		p = strings.ReplaceAll(p, "/", `\`)
		return strings.TrimRight(strings.ToLower(p), `\`)
	case "darwin":
		return strings.TrimRight(strings.ToLower(p), "/")
	default:
		if p == "/" {
			return p
		}
		return strings.TrimRight(p, "/")
	}
}

// Within reports whether path is root or inside root. Both must be cleaned
// absolute paths; links are not resolved.
func Within(root, path string) bool {
	return within(Key(root), Key(path), string(filepath.Separator))
}

func within(rootKey, pathKey, sep string) bool {
	if rootKey == pathKey || rootKey == "/" {
		return true
	}
	return strings.HasPrefix(pathKey, rootKey+sep)
}

// Guard confines paths to a set of root folders, after resolving links.
type Guard struct {
	roots []string // resolved roots
}

// New returns a Guard for the given root folders, which must exist.
func New(roots ...string) (*Guard, error) {
	g := &Guard{}
	for _, r := range roots {
		resolved, err := resolveExisting(r)
		if err != nil {
			return nil, err
		}
		g.roots = append(g.roots, resolved)
	}
	return g, nil
}

// Resolve validates p, resolves every link in it and checks that the target
// is inside one of the roots. p must exist. It returns the resolved path.
func (g *Guard) Resolve(p string) (string, error) {
	resolved, err := resolveExisting(p)
	if err != nil {
		return "", err
	}
	return g.contain(p, resolved)
}

// ResolveNew is Resolve for a path that does not exist yet (a file about to
// be created): its parent folder must exist and be inside a root.
func (g *Guard) ResolveNew(p string) (string, error) {
	cleaned, err := Clean(p)
	if err != nil {
		return "", err
	}
	base := filepath.Base(cleaned)
	if base == "." || base == ".." || base == string(filepath.Separator) {
		return "", invalid(p, "no file name")
	}
	parent, err := resolveExisting(filepath.Dir(cleaned))
	if err != nil {
		return "", err
	}
	return g.contain(p, filepath.Join(parent, base))
}

// Join joins a relative path to root and resolves it with Resolve. rel must
// not be absolute nor contain ".." components.
func (g *Guard) Join(root, rel string) (string, error) {
	if rel == "" || filepath.IsAbs(rel) || filepath.VolumeName(rel) != "" || strings.HasPrefix(rel, `\`) || strings.HasPrefix(rel, "/") {
		return "", invalid(rel, "not a relative path")
	}
	for part := range strings.FieldsFuncSeq(rel, func(r rune) bool { return r == '/' || r == '\\' }) {
		if part == ".." {
			return "", core.E(core.CodePathOutsideRoot, nil, "path", rel)
		}
	}
	return g.Resolve(filepath.Join(root, rel))
}

func (g *Guard) contain(original, resolved string) (string, error) {
	for _, root := range g.roots {
		if Within(root, resolved) {
			return resolved, nil
		}
	}
	return "", core.E(core.CodePathOutsideRoot, nil, "path", original)
}

func resolveExisting(p string) (string, error) {
	cleaned, err := Clean(p)
	if err != nil {
		return "", err
	}
	resolved, err := filepath.EvalSymlinks(cleaned)
	switch {
	case err == nil:
		return filepath.Clean(resolved), nil
	case errors.Is(err, fs.ErrNotExist):
		return "", core.E(core.CodePathNotFound, err, "path", p)
	case errors.Is(err, fs.ErrPermission):
		return "", core.E(core.CodePathAccessDenied, err, "path", p)
	default:
		var pathErr *os.PathError
		if errors.As(err, &pathErr) {
			return "", core.E(core.CodePathInvalid, err, "path", p)
		}
		return "", core.E(core.CodeInternal, err)
	}
}
