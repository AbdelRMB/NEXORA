package settings

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"maps"
	"regexp"
	"slices"
	"sync"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// Kind is the type of a setting value.
type Kind string

// Setting kinds.
const (
	Bool   Kind = "bool"
	Int    Kind = "int"
	String Kind = "string"
	Enum   Kind = "enum"
)

// Definition declares a setting. Modules declare theirs at startup.
type Definition struct {
	Key      string // "<module>.<name>", e.g. "appearance.theme"
	Kind     Kind
	Default  any
	Options  []string // Enum: allowed values
	Min, Max int64    // Int: inclusive bounds (ignored when both are 0)
	// MaxLength bounds String values (0 = 256).
	MaxLength int
	// Pattern, when set, must match String values.
	Pattern *regexp.Regexp
	// Category groups settings in the settings screen.
	Category string
	// Hidden settings are not shown in the generated settings screen.
	Hidden bool
	// RequiresRestart tells the user the change applies after a restart.
	RequiresRestart bool
}

var keyPattern = regexp.MustCompile(`^[a-z][a-zA-Z0-9]*(\.[a-z][a-zA-Z0-9]*)+$`)

// Registry holds the setting definitions and their current values.
type Registry struct {
	db    *db.DB
	bus   *core.Bus
	clock core.Clock

	mu        sync.RWMutex
	defs      map[string]Definition
	values    map[string]any // only values that differ from the default
	listeners []func(keys []string)
}

// NewRegistry returns an empty registry persisted in d. bus may be nil.
func NewRegistry(d *db.DB, bus *core.Bus, clock core.Clock) *Registry {
	return &Registry{db: d, bus: bus, clock: clock, defs: map[string]Definition{}, values: map[string]any{}}
}

// Define declares settings. It fails on a duplicate key or an invalid
// default value: both are programming errors.
func (r *Registry) Define(defs ...Definition) error {
	r.mu.Lock()
	defer r.mu.Unlock()
	for _, def := range defs {
		if !keyPattern.MatchString(def.Key) {
			return fmt.Errorf("setting %q: invalid key", def.Key)
		}
		if _, dup := r.defs[def.Key]; dup {
			return fmt.Errorf("setting %q: defined twice", def.Key)
		}
		if _, err := def.normalize(def.Default); err != nil {
			return fmt.Errorf("setting %q: invalid default: %w", def.Key, err)
		}
		r.defs[def.Key] = def
	}
	return nil
}

// normalize checks v against the definition and returns it in canonical Go
// form (bool, int64 or string).
func (d Definition) normalize(v any) (any, error) {
	invalid := core.E(core.CodeInvalidArgument, nil, "field", d.Key)
	switch d.Kind {
	case Bool:
		if b, ok := v.(bool); ok {
			return b, nil
		}
	case Int:
		var n int64
		switch x := v.(type) {
		case int:
			n = int64(x)
		case int64:
			n = x
		case float64:
			if x != float64(int64(x)) {
				return nil, invalid
			}
			n = int64(x)
		case json.Number:
			parsed, err := x.Int64()
			if err != nil {
				return nil, invalid
			}
			n = parsed
		default:
			return nil, invalid
		}
		if (d.Min != 0 || d.Max != 0) && (n < d.Min || n > d.Max) {
			return nil, invalid
		}
		return n, nil
	case String:
		s, ok := v.(string)
		limit := d.MaxLength
		if limit == 0 {
			limit = 256
		}
		if ok && len(s) <= limit && (d.Pattern == nil || d.Pattern.MatchString(s)) {
			return s, nil
		}
	case Enum:
		if s, ok := v.(string); ok && slices.Contains(d.Options, s) {
			return s, nil
		}
	}
	return nil, invalid
}

// Load reads the stored values. Unknown keys and values that no longer
// validate (after a definition change) are ignored, so the default applies.
func (r *Registry) Load(ctx context.Context) error {
	rows, err := r.db.Read().ListSettings(ctx)
	if err != nil {
		return db.Err(err)
	}
	r.mu.Lock()
	defer r.mu.Unlock()
	clear(r.values)
	for _, row := range rows {
		def, ok := r.defs[row.Key]
		if !ok {
			continue
		}
		v, err := decode(row.ValueJson)
		if err != nil {
			continue
		}
		if v, err = def.normalize(v); err == nil {
			r.values[row.Key] = v
		}
	}
	return nil
}

func decode(raw string) (any, error) {
	dec := json.NewDecoder(bytes.NewReader([]byte(raw)))
	dec.UseNumber()
	var v any
	if err := dec.Decode(&v); err != nil {
		return nil, err
	}
	return v, nil
}

// Value returns the current value of key (its default if not set). It
// panics on an unknown key: keys are constants of the calling module.
func (r *Registry) Value(key string) any {
	r.mu.RLock()
	defer r.mu.RUnlock()
	def, ok := r.defs[key]
	if !ok {
		panic(fmt.Sprintf("settings: unknown key %q", key))
	}
	if v, ok := r.values[key]; ok {
		return v
	}
	v, _ := def.normalize(def.Default)
	return v
}

// Get returns the value of key as T (bool, int64 or string).
func Get[T bool | int64 | string](r *Registry, key string) T {
	v, ok := r.Value(key).(T)
	if !ok {
		panic(fmt.Sprintf("settings: %q is not a %T", key, v))
	}
	return v
}

// All returns the current value of every setting.
func (r *Registry) All() map[string]any {
	r.mu.RLock()
	keys := slices.Collect(maps.Keys(r.defs))
	r.mu.RUnlock()
	out := make(map[string]any, len(keys))
	for _, k := range keys {
		out[k] = r.Value(k)
	}
	return out
}

// Schema returns the definitions sorted by key.
func (r *Registry) Schema() []Definition {
	r.mu.RLock()
	defer r.mu.RUnlock()
	defs := slices.Collect(maps.Values(r.defs))
	slices.SortFunc(defs, func(a, b Definition) int { return cmpString(a.Key, b.Key) })
	return defs
}

func cmpString(a, b string) int {
	switch {
	case a < b:
		return -1
	case a > b:
		return 1
	}
	return 0
}

// Set validates and stores several values atomically. Setting a value equal
// to the default removes it from the database.
func (r *Registry) Set(ctx context.Context, changes map[string]any) error {
	type change struct {
		key       string
		value     any
		isDefault bool
	}
	r.mu.RLock()
	var list []change
	for key, raw := range changes {
		def, ok := r.defs[key]
		if !ok {
			r.mu.RUnlock()
			return core.E(core.CodeInvalidArgument, nil, "field", key)
		}
		v, err := def.normalize(raw)
		if err != nil {
			r.mu.RUnlock()
			return err
		}
		defaultValue, _ := def.normalize(def.Default)
		list = append(list, change{key, v, v == defaultValue})
	}
	r.mu.RUnlock()
	if len(list) == 0 {
		return nil
	}

	now := core.UnixMilli(r.clock.Now())
	err := r.db.Tx(ctx, func(q *sqlc.Queries) error {
		for _, c := range list {
			if c.isDefault {
				if err := q.DeleteSetting(ctx, c.key); err != nil {
					return err
				}
				continue
			}
			data, err := json.Marshal(c.value)
			if err != nil {
				return err
			}
			if err := q.UpsertSetting(ctx, sqlc.UpsertSettingParams{Key: c.key, ValueJson: string(data), UpdatedAt: now}); err != nil {
				return err
			}
		}
		return nil
	})
	if err != nil {
		return err
	}

	keys := make([]string, 0, len(list))
	r.mu.Lock()
	for _, c := range list {
		if c.isDefault {
			delete(r.values, c.key)
		} else {
			r.values[c.key] = c.value
		}
		keys = append(keys, c.key)
	}
	listeners := slices.Clone(r.listeners)
	r.mu.Unlock()
	slices.Sort(keys)
	for _, fn := range listeners {
		fn(keys)
	}
	if r.bus != nil {
		r.bus.Publish(ctx, core.EventSettingsChanged, core.SettingsChanged{Keys: keys})
	}
	return nil
}

// Reset restores the default value of keys (every setting when empty).
func (r *Registry) Reset(ctx context.Context, keys []string) error {
	if len(keys) == 0 {
		r.mu.RLock()
		keys = slices.Collect(maps.Keys(r.defs))
		r.mu.RUnlock()
	}
	changes := make(map[string]any, len(keys))
	for _, k := range keys {
		r.mu.RLock()
		def, ok := r.defs[k]
		r.mu.RUnlock()
		if !ok {
			return core.E(core.CodeInvalidArgument, nil, "field", k)
		}
		changes[k] = def.Default
	}
	return r.Set(ctx, changes)
}

// OnChange registers fn, called after every successful Set with the sorted
// changed keys.
func (r *Registry) OnChange(fn func(keys []string)) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.listeners = append(r.listeners, fn)
}
