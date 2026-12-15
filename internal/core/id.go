package core

import (
	"encoding/json"
	"fmt"

	"github.com/google/uuid"
)

// ID is a time-ordered unique identifier (UUIDv7). It is stored as TEXT in
// the database and serialised as a JSON string.
type ID string

// NewID returns a new UUIDv7 identifier.
func NewID() ID {
	return ID(uuid.Must(uuid.NewV7()).String())
}

// ParseID validates s and returns it in canonical form.
func ParseID(s string) (ID, error) {
	u, err := uuid.Parse(s)
	if err != nil {
		return "", E(CodeInvalidArgument, err, "field", "id")
	}
	return ID(u.String()), nil
}

// String returns the canonical form of the identifier.
func (id ID) String() string { return string(id) }

// IsZero reports whether the identifier is empty.
func (id ID) IsZero() bool { return id == "" }

// UnmarshalJSON accepts only valid identifiers or the empty string.
func (id *ID) UnmarshalJSON(data []byte) error {
	var s string
	if err := json.Unmarshal(data, &s); err != nil {
		return fmt.Errorf("decode id: %w", err)
	}
	if s == "" {
		*id = ""
		return nil
	}
	parsed, err := ParseID(s)
	if err != nil {
		return err
	}
	*id = parsed
	return nil
}
