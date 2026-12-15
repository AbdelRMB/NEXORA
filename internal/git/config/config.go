// Package config reads Git configuration files and HEAD without running
// git. It is used by project discovery, which must classify thousands of
// repositories quickly; exact values (includes, global configuration) are
// read later through the git command line.
package config

import (
	"errors"
	"fmt"
	"slices"
	"strings"
)

// MaxSize is the largest configuration file parsed. Real files are a few
// kilobytes; anything bigger is not a Git configuration.
const MaxSize = 1 << 20

// Entry is one "key = value" line. Section and Key are lower-case (Git
// compares them case-insensitively); Subsection keeps its case.
type Entry struct {
	Section    string
	Subsection string
	Key        string
	Value      string
}

// Config is a parsed configuration file, in file order.
type Config struct {
	Entries []Entry
}

// ErrSyntax is wrapped by every parse error.
var ErrSyntax = errors.New("invalid git configuration")

// Parse parses the content of a Git configuration file.
func Parse(data []byte) (*Config, error) {
	if len(data) > MaxSize {
		return nil, fmt.Errorf("%w: file too large", ErrSyntax)
	}
	p := parser{src: []rune(string(data)), line: 1}
	if err := p.parse(); err != nil {
		return nil, err
	}
	return &Config{Entries: p.entries}, nil
}

type parser struct {
	src        []rune
	pos        int
	line       int
	section    string
	subsection string
	entries    []Entry
}

func (p *parser) errorf(format string, args ...any) error {
	return fmt.Errorf("%w: line %d: %s", ErrSyntax, p.line, fmt.Sprintf(format, args...))
}

func (p *parser) peek() (rune, bool) {
	if p.pos >= len(p.src) {
		return 0, false
	}
	return p.src[p.pos], true
}

func (p *parser) next() (rune, bool) {
	r, ok := p.peek()
	if ok {
		p.pos++
		if r == '\n' {
			p.line++
		}
	}
	return r, ok
}

func isSpace(r rune) bool { return r == ' ' || r == '\t' || r == '\r' || r == '\f' || r == '\v' }

func isKeyChar(r rune) bool {
	return r == '-' || r >= 'a' && r <= 'z' || r >= 'A' && r <= 'Z' || r >= '0' && r <= '9'
}

func (p *parser) skipSpaces() {
	for r, ok := p.peek(); ok && isSpace(r); r, ok = p.peek() {
		p.pos++
	}
}

func (p *parser) skipLine() {
	for r, ok := p.next(); ok && r != '\n'; r, ok = p.next() {
	}
}

func (p *parser) parse() error {
	// A UTF-8 byte order mark is allowed at the start of the file.
	if r, ok := p.peek(); ok && r == '\uFEFF' {
		p.pos++
	}
	for {
		p.skipSpaces()
		r, ok := p.peek()
		switch {
		case !ok:
			return nil
		case r == '\n':
			p.next()
		case r == '#' || r == ';':
			p.skipLine()
		case r == '[':
			p.next()
			if err := p.parseSection(); err != nil {
				return err
			}
		case isKeyChar(r):
			if p.section == "" {
				return p.errorf("key outside of a section")
			}
			if err := p.parseEntry(); err != nil {
				return err
			}
		default:
			return p.errorf("unexpected character %q", r)
		}
	}
}

// parseSection reads `section]`, `section "sub"]` or the deprecated
// `section.sub]` form. The opening bracket is already consumed.
func (p *parser) parseSection() error {
	var name strings.Builder
	for {
		r, ok := p.next()
		if !ok || r == '\n' {
			return p.errorf("unterminated section header")
		}
		if r == ']' {
			full := strings.ToLower(name.String())
			if full == "" {
				return p.errorf("empty section name")
			}
			// Deprecated [section.sub] form: the subsection is lower-cased.
			p.section, p.subsection, _ = strings.Cut(full, ".")
			return nil
		}
		if isSpace(r) {
			p.skipSpaces()
			return p.parseSubsection(strings.ToLower(name.String()))
		}
		if !isKeyChar(r) && r != '.' {
			return p.errorf("invalid section name")
		}
		name.WriteRune(r)
	}
}

func (p *parser) parseSubsection(section string) error {
	if section == "" {
		return p.errorf("empty section name")
	}
	if r, ok := p.next(); !ok || r != '"' {
		return p.errorf("expected a quoted subsection")
	}
	var sub strings.Builder
	for {
		r, ok := p.next()
		if !ok || r == '\n' {
			return p.errorf("unterminated subsection")
		}
		if r == '"' {
			break
		}
		if r == '\\' {
			if r, ok = p.next(); !ok || r == '\n' {
				return p.errorf("unterminated subsection")
			}
		}
		sub.WriteRune(r)
	}
	if r, ok := p.next(); !ok || r != ']' {
		return p.errorf("expected ] after the subsection")
	}
	p.section, p.subsection = section, sub.String()
	return nil
}

func (p *parser) parseEntry() error {
	var key strings.Builder
	for r, ok := p.peek(); ok && isKeyChar(r); r, ok = p.peek() {
		key.WriteRune(r)
		p.pos++
	}
	k := strings.ToLower(key.String())
	if c := k[0]; c < 'a' || c > 'z' {
		return p.errorf("key must start with a letter")
	}
	p.skipSpaces()
	r, ok := p.peek()
	value := "true" // a key without "=" is a boolean set to true
	switch {
	case !ok || r == '\n':
	case r == '#' || r == ';':
		p.skipLine()
		p.entries = append(p.entries, Entry{p.section, p.subsection, k, value})
		return nil
	case r == '=':
		p.next()
		v, err := p.parseValue()
		if err != nil {
			return err
		}
		value = v
	default:
		return p.errorf("expected = after key %q", k)
	}
	p.entries = append(p.entries, Entry{p.section, p.subsection, k, value})
	return nil
}

// parseValue reads a value up to the end of the line, handling quotes,
// escapes, line continuations and trailing comments.
func (p *parser) parseValue() (string, error) {
	var out strings.Builder
	quoted := false
	pendingSpace := 0 // whitespace kept only if followed by more content
	started := false
	for {
		r, ok := p.next()
		if !ok || (r == '\n' && !quoted) {
			if quoted {
				return "", p.errorf("unterminated quoted value")
			}
			return out.String(), nil
		}
		switch {
		case r == '\n':
			return "", p.errorf("unterminated quoted value")
		case !quoted && (r == '#' || r == ';'):
			p.skipLine()
			return out.String(), nil
		case isSpace(r) && !quoted:
			if started {
				pendingSpace++
			}
			continue
		}
		if pendingSpace > 0 {
			out.WriteString(strings.Repeat(" ", pendingSpace))
			pendingSpace = 0
		}
		switch r {
		case '"':
			quoted = !quoted
			started = true
		case '\\':
			e, ok := p.next()
			if !ok {
				return "", p.errorf("unterminated escape")
			}
			switch e {
			case '\n':
				// Line continuation: the value goes on with the next line.
			case '\r':
				if n, ok := p.peek(); ok && n == '\n' {
					p.next()
				}
			case 'n':
				out.WriteByte('\n')
			case 't':
				out.WriteByte('\t')
			case 'b':
				s := out.String()
				if s != "" {
					rs := []rune(s)
					out.Reset()
					out.WriteString(string(rs[:len(rs)-1]))
				}
			case '"', '\\':
				out.WriteRune(e)
			default:
				return "", p.errorf("invalid escape \\%c", e)
			}
			started = true
		default:
			out.WriteRune(r)
			started = true
		}
	}
}

// Get returns the last value of section.subsection.key and whether it is
// set. section and key are case-insensitive.
func (c *Config) Get(section, subsection, key string) (string, bool) {
	section, key = strings.ToLower(section), strings.ToLower(key)
	for i := len(c.Entries) - 1; i >= 0; i-- {
		e := c.Entries[i]
		if e.Section == section && e.Subsection == subsection && e.Key == key {
			return e.Value, true
		}
	}
	return "", false
}

// GetAll returns every value of section.subsection.key, in file order.
func (c *Config) GetAll(section, subsection, key string) []string {
	section, key = strings.ToLower(section), strings.ToLower(key)
	var values []string
	for _, e := range c.Entries {
		if e.Section == section && e.Subsection == subsection && e.Key == key {
			values = append(values, e.Value)
		}
	}
	return values
}

// Subsections returns the subsections of section, in order of appearance.
func (c *Config) Subsections(section string) []string {
	section = strings.ToLower(section)
	var subs []string
	for _, e := range c.Entries {
		if e.Section == section && !slices.Contains(subs, e.Subsection) {
			subs = append(subs, e.Subsection)
		}
	}
	return subs
}

// HasIncludes reports whether the file includes other files. Their values
// are not read here: callers needing exact values use the git command line.
func (c *Config) HasIncludes() bool {
	return slices.ContainsFunc(c.Entries, func(e Entry) bool {
		return (e.Section == "include" || e.Section == "includeif") && e.Key == "path"
	})
}

// IsBare reports whether core.bare is true.
func (c *Config) IsBare() bool {
	v, _ := c.Get("core", "", "bare")
	return ParseBool(v)
}

// ParseBool interprets a Git boolean ("true", "yes", "on", "1").
func ParseBool(v string) bool {
	switch strings.ToLower(strings.TrimSpace(v)) {
	case "true", "yes", "on", "1":
		return true
	}
	return false
}
