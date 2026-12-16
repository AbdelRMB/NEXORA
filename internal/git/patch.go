package git

import (
	"strconv"
	"strings"
)

// LineKind is the kind of a line of a diff.
type LineKind string

// Kinds of diff lines.
const (
	LineContext LineKind = "context"
	LineAdded   LineKind = "added"
	LineDeleted LineKind = "deleted"
)

// DiffLine is one line of a hunk. Old and New are its line numbers in the
// two versions (0 when the line is absent from that side).
type DiffLine struct {
	Kind LineKind
	Text string
	Old  int
	New  int
	// NoNewline is true when the line ends the file without a line break.
	NoNewline bool
}

// Hunk is a block of changes.
type Hunk struct {
	Header   string // "@@ -1,3 +1,4 @@ func main"
	OldStart int
	OldLines int
	NewStart int
	NewLines int
	Lines    []DiffLine
}

// FileStatus is what happened to a file.
type FileStatus string

// File statuses.
const (
	FileModified FileStatus = "modified"
	FileAdded    FileStatus = "added"
	FileDeleted  FileStatus = "deleted"
	FileRenamed  FileStatus = "renamed"
	FileCopied   FileStatus = "copied"
)

// FileDiff is the diff of one file.
type FileDiff struct {
	Path       string
	OldPath    string // source of a rename or copy, else Path
	Status     FileStatus
	OldMode    string
	NewMode    string
	Binary     bool
	Similarity int // renames and copies, in percent
	Hunks      []Hunk
	Additions  int
	Deletions  int
}

// ParsePatch reads a unified patch ("git diff --patch", "git show"). It
// accepts what git prints and never fails on unknown extended headers.
func ParsePatch(patch string) ([]FileDiff, error) {
	files := []FileDiff{}
	var f *FileDiff
	var h *Hunk
	oldLine, newLine := 0, 0
	lines := strings.Split(patch, "\n")
	if n := len(lines); n > 0 && lines[n-1] == "" {
		lines = lines[:n-1]
	}
	for _, raw := range lines {
		line := strings.TrimSuffix(raw, "\r")
		if strings.HasPrefix(line, "diff --git ") || strings.HasPrefix(line, "diff --cc ") || strings.HasPrefix(line, "diff --combined ") {
			files = append(files, FileDiff{Status: FileModified})
			f, h = &files[len(files)-1], nil
			f.Path, f.OldPath = headerPaths(line)
			continue
		}
		if f == nil {
			continue
		}
		if h != nil && line != "" && strings.Contains("+- \\", line[:1]) {
			switch line[0] {
			case '+':
				h.Lines = append(h.Lines, DiffLine{Kind: LineAdded, Text: raw[1:], New: newLine})
				newLine++
				f.Additions++
			case '-':
				h.Lines = append(h.Lines, DiffLine{Kind: LineDeleted, Text: raw[1:], Old: oldLine})
				oldLine++
				f.Deletions++
			case ' ':
				h.Lines = append(h.Lines, DiffLine{Kind: LineContext, Text: raw[1:], Old: oldLine, New: newLine})
				oldLine++
				newLine++
			case '\\': // "\ No newline at end of file"
				if n := len(h.Lines); n > 0 {
					h.Lines[n-1].NoNewline = true
				}
			}
			continue
		}
		if strings.HasPrefix(line, "@@") {
			f.Hunks = append(f.Hunks, parseHunkHeader(line))
			h = &f.Hunks[len(f.Hunks)-1]
			oldLine, newLine = h.OldStart, h.NewStart
			continue
		}
		if h != nil && line == "" {
			// An empty context line whose leading space was removed.
			h.Lines = append(h.Lines, DiffLine{Kind: LineContext, Old: oldLine, New: newLine})
			oldLine++
			newLine++
			continue
		}
		parseExtendedHeader(f, line)
	}
	for i := range files {
		for j := range files[i].Hunks {
			for k := range files[i].Hunks[j].Lines {
				files[i].Hunks[j].Lines[k].Text = strings.TrimSuffix(files[i].Hunks[j].Lines[k].Text, "\r")
			}
		}
	}
	return files, nil
}

func parseExtendedHeader(f *FileDiff, line string) {
	switch {
	case strings.HasPrefix(line, "new file mode "):
		f.Status, f.NewMode = FileAdded, strings.TrimPrefix(line, "new file mode ")
	case strings.HasPrefix(line, "deleted file mode "):
		f.Status, f.OldMode = FileDeleted, strings.TrimPrefix(line, "deleted file mode ")
	case strings.HasPrefix(line, "old mode "):
		f.OldMode = strings.TrimPrefix(line, "old mode ")
	case strings.HasPrefix(line, "new mode "):
		f.NewMode = strings.TrimPrefix(line, "new mode ")
	case strings.HasPrefix(line, "rename from "):
		f.Status, f.OldPath = FileRenamed, unquote(strings.TrimPrefix(line, "rename from "))
	case strings.HasPrefix(line, "rename to "):
		f.Path = unquote(strings.TrimPrefix(line, "rename to "))
	case strings.HasPrefix(line, "copy from "):
		f.Status, f.OldPath = FileCopied, unquote(strings.TrimPrefix(line, "copy from "))
	case strings.HasPrefix(line, "copy to "):
		f.Path = unquote(strings.TrimPrefix(line, "copy to "))
	case strings.HasPrefix(line, "similarity index "):
		f.Similarity, _ = strconv.Atoi(strings.TrimSuffix(strings.TrimPrefix(line, "similarity index "), "%"))
	case strings.HasPrefix(line, "Binary files ") || line == "GIT binary patch":
		f.Binary = true
	case strings.HasPrefix(line, "--- "):
		if p := strings.TrimPrefix(line, "--- "); p != "/dev/null" {
			f.OldPath = stripPrefix(unquote(p), "a/")
		}
	case strings.HasPrefix(line, "+++ "):
		if p := strings.TrimPrefix(line, "+++ "); p != "/dev/null" {
			f.Path = stripPrefix(unquote(p), "b/")
		}
	}
}

func stripPrefix(p, prefix string) string { return strings.TrimPrefix(p, prefix) }

// headerPaths reads "diff --git a/X b/Y". Quoted paths are unquoted; when
// the paths are not quoted and contain spaces, the two equal halves of a
// non-rename are recognised.
func headerPaths(line string) (path, old string) {
	rest := line[strings.Index(line, " ")+1:]
	rest = rest[strings.Index(rest, " ")+1:] // after "diff --git "
	if strings.HasPrefix(rest, "--cc ") || strings.HasPrefix(rest, "--combined ") {
		p := rest[strings.Index(rest, " ")+1:]
		return unquote(p), unquote(p)
	}
	if strings.HasPrefix(rest, "\"") {
		a, b, ok := splitQuoted(rest)
		if ok {
			return stripPrefix(b, "b/"), stripPrefix(a, "a/")
		}
	}
	// "a/P b/P": 2*len(P) + 5 characters.
	if n := len(rest); (n-5)%2 == 0 && n > 5 {
		half := (n - 5) / 2
		a, b := rest[:2+half], rest[3+half:]
		if strings.HasPrefix(a, "a/") && strings.HasPrefix(b, "b/") && a[2:] == b[2:] {
			return b[2:], a[2:]
		}
	}
	if i := strings.Index(rest, " b/"); i > 0 {
		return rest[i+3:], stripPrefix(rest[:i], "a/")
	}
	return rest, rest
}

// splitQuoted splits two paths, either of which may be C-quoted.
func splitQuoted(s string) (a, b string, ok bool) {
	first, rest, ok := readPath(s)
	if !ok || !strings.HasPrefix(rest, " ") {
		return "", "", false
	}
	second, _, ok := readPath(rest[1:])
	return first, second, ok
}

func readPath(s string) (string, string, bool) {
	if !strings.HasPrefix(s, "\"") {
		i := strings.Index(s, " ")
		if i < 0 {
			return s, "", true
		}
		return s[:i], s[i:], true
	}
	for i := 1; i < len(s); i++ {
		if s[i] == '\\' {
			i++
			continue
		}
		if s[i] == '"' {
			return unquote(s[:i+1]), s[i+1:], true
		}
	}
	return "", "", false
}

// unquote reads a path that git may have C-quoted ("\"a\\tb\"").
func unquote(p string) string {
	if len(p) < 2 || p[0] != '"' || p[len(p)-1] != '"' {
		return p
	}
	var b strings.Builder
	for i := 1; i < len(p)-1; i++ {
		c := p[i]
		if c != '\\' || i+1 >= len(p)-1 {
			b.WriteByte(c)
			continue
		}
		i++
		switch p[i] {
		case 'n':
			b.WriteByte('\n')
		case 't':
			b.WriteByte('\t')
		case 'r':
			b.WriteByte('\r')
		case 'a':
			b.WriteByte('\a')
		case 'b':
			b.WriteByte('\b')
		case 'f':
			b.WriteByte('\f')
		case 'v':
			b.WriteByte('\v')
		case '0', '1', '2', '3':
			if i+2 < len(p)-1 {
				if v, err := strconv.ParseUint(p[i:i+3], 8, 8); err == nil {
					b.WriteByte(byte(v))
					i += 2
					continue
				}
			}
			b.WriteByte(p[i])
		default:
			b.WriteByte(p[i])
		}
	}
	return b.String()
}

// parseHunkHeader reads "@@ -a,b +c,d @@ section".
func parseHunkHeader(line string) Hunk {
	h := Hunk{Header: line, OldLines: 1, NewLines: 1}
	end := strings.Index(line[2:], "@@")
	if end < 0 {
		return h
	}
	for field := range strings.FieldsSeq(line[2 : end+2]) {
		start, count, hasCount := strings.Cut(field[1:], ",")
		s, _ := strconv.Atoi(start)
		c := 1
		if hasCount {
			c, _ = strconv.Atoi(count)
		}
		switch field[0] {
		case '-':
			h.OldStart, h.OldLines = s, c
		case '+':
			h.NewStart, h.NewLines = s, c
		}
	}
	return h
}
