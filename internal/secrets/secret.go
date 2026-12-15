package secrets

import "log/slog"

const masked = "***"

// Secret holds a sensitive value (token, password). Every way of printing,
// logging or serialising it yields "***": only Reveal returns the value, and
// only HTTP clients and the secret store may call it.
type Secret struct {
	value string
}

// New wraps a sensitive value.
func New(value string) Secret { return Secret{value: value} }

// Reveal returns the raw value.
func (s Secret) Reveal() string { return s.value }

// IsZero reports whether the secret is empty.
func (s Secret) IsZero() bool { return s.value == "" }

// String returns "***".
func (Secret) String() string { return masked }

// GoString returns "***" (used by %#v).
func (Secret) GoString() string { return masked }

// MarshalJSON returns "***".
func (Secret) MarshalJSON() ([]byte, error) { return []byte(`"` + masked + `"`), nil }

// MarshalText returns "***".
func (Secret) MarshalText() ([]byte, error) { return []byte(masked), nil }

// LogValue returns "***" for slog.
func (Secret) LogValue() slog.Value { return slog.StringValue(masked) }
