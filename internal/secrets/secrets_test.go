package secrets

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

const token = "ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcd0123"

func TestSecretNeverPrints(t *testing.T) {
	s := New(token)
	data, _ := json.Marshal(struct{ T Secret }{s})
	outputs := []string{
		fmt.Sprint(s), fmt.Sprintf("%v %+v %#v %s", s, s, s, s), string(data),
		fmt.Sprintf("%v", struct{ T Secret }{s}),
	}
	for _, out := range outputs {
		if strings.Contains(out, token) {
			t.Fatalf("secret leaked: %s", out)
		}
	}
	if s.Reveal() != token {
		t.Fatal("Reveal")
	}
}

func TestVaultStore(t *testing.T) {
	ctx := context.Background()
	store := NewMemoryStore()
	if err := store.Set(ctx, "github:1", New(token)); err != nil {
		t.Fatal(err)
	}
	if err := store.Set(ctx, "env:p:API_KEY", New("v")); err != nil {
		t.Fatal(err)
	}
	got, err := store.Get(ctx, "github:1")
	if err != nil || got.Reveal() != token {
		t.Fatalf("Get: %v", err)
	}
	refs, _ := store.ListRefs(ctx)
	if strings.Join(refs, ",") != "env:p:API_KEY,github:1" {
		t.Fatalf("refs %v", refs)
	}
	if err := store.Delete(ctx, "github:1"); err != nil {
		t.Fatal(err)
	}
	if err := store.Delete(ctx, "github:1"); err != nil {
		t.Fatal("deleting twice must succeed")
	}
	if _, err := store.Get(ctx, "github:1"); core.CodeOf(err) != core.CodeSecretNotFound {
		t.Fatalf("got %v", err)
	}
	if err := store.Set(ctx, "github:2", New(strings.Repeat("x", MaxSize+1))); core.CodeOf(err) != core.CodeSecretTooLarge {
		t.Fatalf("got %v", err)
	}
	for _, ref := range []string{"", "noprefix", indexRef} {
		if err := store.Set(ctx, ref, New("x")); core.CodeOf(err) != core.CodeInvalidArgument {
			t.Fatalf("ref %q accepted", ref)
		}
	}
}

func TestUnavailableVaultNeverFallsBack(t *testing.T) {
	backend := NewMemory()
	backend.Unavailable = true
	store := NewVaultStore(backend)
	err := store.Set(context.Background(), "github:1", New(token))
	if core.CodeOf(err) != core.CodeSecretStoreUnavailable {
		t.Fatalf("got %v", err)
	}
	if len(backend.entries) != 0 {
		t.Fatal("value stored despite the error")
	}
}

func TestRedactingHandler(t *testing.T) {
	corpus := []string{
		token,
		"gho_" + strings.Repeat("a", 36),
		"ghu_" + strings.Repeat("b", 36),
		"ghs_" + strings.Repeat("c", 36),
		"ghr_" + strings.Repeat("d", 36),
		"github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyz",
		"hunter2pass",
		"MIIEvQIBADANBgkqhkiG9w0BAQEFAASC",
		"sk-bearer-value-123456",
	}
	var buf bytes.Buffer
	logger := slog.New(NewRedactingHandler(slog.NewJSONHandler(&buf, nil)))
	logger = logger.With("init", "token "+corpus[1])

	logger.Info("push with "+corpus[0],
		"url", "https://user:"+corpus[6]+"@github.com/o/r.git",
		"header", "Authorization: Bearer "+corpus[8],
		slog.Group("nested", "err", errors.New("failed "+corpus[2]), "raw", []byte(corpus[3])),
		"list", []string{corpus[4], corpus[5]},
		"key", "-----BEGIN RSA PRIVATE KEY-----\n"+corpus[7]+"\n-----END RSA PRIVATE KEY-----",
		"secret", New("plain-value-xyz"),
	)
	out := buf.String()
	for _, s := range append(corpus, "plain-value-xyz") {
		if strings.Contains(out, s) {
			t.Errorf("leaked %q in %s", s, out)
		}
	}
	if !strings.Contains(out, "github.com/o/r.git") {
		t.Errorf("non-secret text lost: %s", out)
	}
}
