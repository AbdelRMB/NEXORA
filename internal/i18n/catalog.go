package i18n

import (
	"encoding/json"
	"fmt"
	"io/fs"
	"path"
	"regexp"
	"sort"
	"strings"
)

// SourceLanguage is the language every other language translates.
const SourceLanguage = "en"

// Catalog holds the messages of every language, keyed "namespace:key".
type Catalog struct {
	messages map[string]map[string]string
}

// Load reads <root>/<language>/<namespace>.json from fsys.
func Load(fsys fs.FS, root string) (*Catalog, error) {
	languages, err := fs.ReadDir(fsys, root)
	if err != nil {
		return nil, fmt.Errorf("read locales: %w", err)
	}
	c := &Catalog{messages: map[string]map[string]string{}}
	for _, language := range languages {
		if !language.IsDir() {
			continue
		}
		dir := path.Join(root, language.Name())
		files, err := fs.ReadDir(fsys, dir)
		if err != nil {
			return nil, fmt.Errorf("read %s: %w", dir, err)
		}
		messages := map[string]string{}
		for _, file := range files {
			namespace, ok := strings.CutSuffix(file.Name(), ".json")
			if !ok || file.IsDir() {
				continue
			}
			data, err := fs.ReadFile(fsys, path.Join(dir, file.Name()))
			if err != nil {
				return nil, fmt.Errorf("read %s: %w", file.Name(), err)
			}
			var tree map[string]any
			if err := json.Unmarshal(data, &tree); err != nil {
				return nil, fmt.Errorf("parse %s/%s: %w", language.Name(), file.Name(), err)
			}
			if err := flatten(tree, namespace+":", messages); err != nil {
				return nil, fmt.Errorf("%s/%s: %w", language.Name(), file.Name(), err)
			}
		}
		c.messages[language.Name()] = messages
	}
	if _, ok := c.messages[SourceLanguage]; !ok {
		return nil, fmt.Errorf("missing source language %q", SourceLanguage)
	}
	return c, nil
}

func flatten(tree map[string]any, prefix string, out map[string]string) error {
	for key, value := range tree {
		switch v := value.(type) {
		case string:
			out[prefix+key] = v
		case map[string]any:
			if err := flatten(v, prefix+key+".", out); err != nil {
				return err
			}
		default:
			return fmt.Errorf("key %s%s: unexpected %T", prefix, key, value)
		}
	}
	return nil
}

// Languages returns the available languages, sorted.
func (c *Catalog) Languages() []string {
	languages := make([]string, 0, len(c.messages))
	for language := range c.messages {
		languages = append(languages, language)
	}
	sort.Strings(languages)
	return languages
}

// Match returns the first available language among the preferred tags
// ("fr-FR", "en"), or the source language.
func (c *Catalog) Match(preferred ...string) string {
	for _, tag := range preferred {
		base, _, _ := strings.Cut(strings.ToLower(strings.ReplaceAll(tag, "_", "-")), "-")
		if _, ok := c.messages[base]; ok {
			return base
		}
	}
	return SourceLanguage
}

var argument = regexp.MustCompile(`\{\s*([A-Za-z0-9_]+)\s*\}`)

// T returns the message of key ("namespace:key") in language, falling back
// to the source language, then to the key itself. Simple ICU arguments
// ({name}) are replaced by params; plural and select forms are not supported
// here, so native texts must not use them.
func (c *Catalog) T(language, key string, params map[string]string) string {
	message, ok := c.messages[language][key]
	if !ok {
		message, ok = c.messages[SourceLanguage][key]
	}
	if !ok {
		return key
	}
	return argument.ReplaceAllStringFunc(message, func(match string) string {
		name := argument.FindStringSubmatch(match)[1]
		if value, ok := params[name]; ok {
			return value
		}
		return match
	})
}
