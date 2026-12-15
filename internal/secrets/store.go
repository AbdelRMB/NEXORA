package secrets

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"
	"sync"

	"github.com/zalando/go-keyring"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// ServiceName is the service under which entries are stored in the system
// vault (Windows Credential Manager, macOS Keychain, Secret Service).
const ServiceName = "NEXORA"

// MaxSize is the largest value accepted. Windows Credential Manager refuses
// blobs above 2560 bytes.
const MaxSize = 2560

// indexRef is the entry listing the references stored by the application,
// since the vaults cannot enumerate them portably. It contains no secret.
const indexRef = "nexora:index"

// Store keeps secrets in a vault. References are namespaced strings such as
// "github:<account id>" or "env:<profile id>:<variable>".
type Store interface {
	Get(ctx context.Context, ref string) (Secret, error)
	Set(ctx context.Context, ref string, value Secret) error
	Delete(ctx context.Context, ref string) error
	ListRefs(ctx context.Context) ([]string, error)
}

func validRef(ref string) error {
	if ref == "" || ref == indexRef || len(ref) > 256 || !strings.Contains(ref, ":") {
		return core.E(core.CodeInvalidArgument, nil, "field", "ref")
	}
	return nil
}

// Backend is the raw vault used by VaultStore. keyring is the production
// backend; tests use NewMemory.
type Backend interface {
	Get(service, user string) (string, error)
	Set(service, user, password string) error
	Delete(service, user string) error
}

type keyringBackend struct{}

func (keyringBackend) Get(s, u string) (string, error) { return keyring.Get(s, u) }
func (keyringBackend) Set(s, u, p string) error        { return keyring.Set(s, u, p) }
func (keyringBackend) Delete(s, u string) error        { return keyring.Delete(s, u) }

// VaultStore implements Store on top of a Backend. It never falls back to
// storing secrets in clear: when the vault is unavailable, every call fails
// with SECRET_STORE_UNAVAILABLE.
type VaultStore struct {
	backend Backend
	mu      sync.Mutex // serialises index updates
}

// NewSystemStore returns the store backed by the system vault.
func NewSystemStore() *VaultStore { return &VaultStore{backend: keyringBackend{}} }

// NewMemoryStore returns a store kept in memory, for tests.
func NewMemoryStore() *VaultStore { return &VaultStore{backend: NewMemory()} }

func mapErr(err error, ref string) error {
	switch {
	case err == nil:
		return nil
	case errors.Is(err, keyring.ErrNotFound):
		return core.E(core.CodeSecretNotFound, nil, "ref", ref)
	case errors.Is(err, keyring.ErrSetDataTooBig):
		return core.E(core.CodeSecretTooLarge, nil, "ref", ref)
	default:
		// The cause may echo vault internals but never the value.
		return core.E(core.CodeSecretStoreUnavailable, err)
	}
}

// Get returns the secret stored under ref.
func (s *VaultStore) Get(ctx context.Context, ref string) (Secret, error) {
	if err := validRef(ref); err != nil {
		return Secret{}, err
	}
	if err := ctx.Err(); err != nil {
		return Secret{}, core.AsAppError(err)
	}
	value, err := s.backend.Get(ServiceName, ref)
	if err != nil {
		return Secret{}, mapErr(err, ref)
	}
	return New(value), nil
}

// Set stores value under ref, replacing any previous value.
func (s *VaultStore) Set(ctx context.Context, ref string, value Secret) error {
	if err := validRef(ref); err != nil {
		return err
	}
	if len(value.Reveal()) > MaxSize {
		return core.E(core.CodeSecretTooLarge, nil, "ref", ref)
	}
	if err := ctx.Err(); err != nil {
		return core.AsAppError(err)
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if err := s.backend.Set(ServiceName, ref, value.Reveal()); err != nil {
		return mapErr(err, ref)
	}
	return s.updateIndex(func(refs []string) []string {
		if slices.Contains(refs, ref) {
			return refs
		}
		return append(refs, ref)
	})
}

// Delete removes ref. Deleting a missing reference is not an error.
func (s *VaultStore) Delete(ctx context.Context, ref string) error {
	if err := validRef(ref); err != nil {
		return err
	}
	if err := ctx.Err(); err != nil {
		return core.AsAppError(err)
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if err := s.backend.Delete(ServiceName, ref); err != nil && !errors.Is(err, keyring.ErrNotFound) {
		return mapErr(err, ref)
	}
	return s.updateIndex(func(refs []string) []string {
		return slices.DeleteFunc(refs, func(r string) bool { return r == ref })
	})
}

// ListRefs returns the references stored by the application, sorted.
func (s *VaultStore) ListRefs(ctx context.Context) ([]string, error) {
	if err := ctx.Err(); err != nil {
		return nil, core.AsAppError(err)
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	refs, err := s.readIndex()
	if err != nil {
		return nil, err
	}
	slices.Sort(refs)
	return refs, nil
}

func (s *VaultStore) readIndex() ([]string, error) {
	raw, err := s.backend.Get(ServiceName, indexRef)
	if errors.Is(err, keyring.ErrNotFound) {
		return nil, nil
	}
	if err != nil {
		return nil, mapErr(err, indexRef)
	}
	var refs []string
	if err := json.Unmarshal([]byte(raw), &refs); err != nil {
		return nil, core.E(core.CodeSecretStoreUnavailable, fmt.Errorf("decode index: %w", err))
	}
	return refs, nil
}

func (s *VaultStore) updateIndex(change func([]string) []string) error {
	refs, err := s.readIndex()
	if err != nil {
		return err
	}
	refs = change(refs)
	if len(refs) == 0 {
		if err := s.backend.Delete(ServiceName, indexRef); err != nil && !errors.Is(err, keyring.ErrNotFound) {
			return mapErr(err, indexRef)
		}
		return nil
	}
	data, err := json.Marshal(refs)
	if err != nil {
		return core.E(core.CodeInternal, err)
	}
	return mapErr(s.backend.Set(ServiceName, indexRef, string(data)), indexRef)
}

// Memory is an in-memory Backend for tests. It enforces MaxSize like the
// Windows vault.
type Memory struct {
	mu      sync.Mutex
	entries map[string]string
	// Unavailable makes every call fail, to test the error path.
	Unavailable bool
}

// NewMemory returns an empty in-memory backend.
func NewMemory() *Memory { return &Memory{entries: map[string]string{}} }

var errUnavailable = errors.New("vault unavailable")

// Get implements Backend.
func (m *Memory) Get(service, user string) (string, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.Unavailable {
		return "", errUnavailable
	}
	v, ok := m.entries[service+"\x00"+user]
	if !ok {
		return "", keyring.ErrNotFound
	}
	return v, nil
}

// Set implements Backend.
func (m *Memory) Set(service, user, password string) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.Unavailable {
		return errUnavailable
	}
	if len(password) > MaxSize {
		return keyring.ErrSetDataTooBig
	}
	m.entries[service+"\x00"+user] = password
	return nil
}

// Delete implements Backend.
func (m *Memory) Delete(service, user string) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.Unavailable {
		return errUnavailable
	}
	if _, ok := m.entries[service+"\x00"+user]; !ok {
		return keyring.ErrNotFound
	}
	delete(m.entries, service+"\x00"+user)
	return nil
}

// NewVaultStore returns a store on top of backend.
func NewVaultStore(backend Backend) *VaultStore { return &VaultStore{backend: backend} }
