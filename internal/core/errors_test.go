package core

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"testing"
)

func TestAppErrorJSONHidesCause(t *testing.T) {
	err := E(CodeDBBusy, errors.New("database is locked: C:\\secret\\path"), "table", "projects")
	data, jerr := json.Marshal(err)
	if jerr != nil {
		t.Fatal(jerr)
	}
	want := `{"code":"DB_BUSY","params":{"table":"projects"},"retryable":true}`
	if string(data) != want {
		t.Fatalf("got %s, want %s", data, want)
	}
}

func TestCodeOf(t *testing.T) {
	wrapped := fmt.Errorf("load: %w", E(CodeNotFound, nil))
	cases := map[error]ErrorCode{
		nil:                       "",
		wrapped:                   CodeNotFound,
		context.Canceled:          CodeCancelled,
		context.DeadlineExceeded:  CodeTimeout,
		errors.New("raw message"): CodeInternal,
	}
	for err, want := range cases {
		if got := CodeOf(err); got != want {
			t.Errorf("CodeOf(%v) = %q, want %q", err, got, want)
		}
	}
}

func TestAsAppErrorKeepsCause(t *testing.T) {
	cause := errors.New("boom")
	appErr := AsAppError(cause)
	if !errors.Is(appErr, cause) {
		t.Fatal("cause lost")
	}
	data, _ := json.Marshal(appErr)
	if string(data) != `{"code":"INTERNAL","params":{},"retryable":false}` {
		t.Fatalf("untyped error leaked: %s", data)
	}
}

func TestIDs(t *testing.T) {
	a, b := NewID(), NewID()
	if a == b || a.IsZero() {
		t.Fatal("ids must be unique")
	}
	if a > b {
		t.Fatal("UUIDv7 must be time-ordered")
	}
	if _, err := ParseID("not-an-id"); CodeOf(err) != CodeInvalidArgument {
		t.Fatalf("got %v", err)
	}
	var decoded struct{ ID ID }
	if err := json.Unmarshal([]byte(`{"ID":"`+a.String()+`"}`), &decoded); err != nil || decoded.ID != a {
		t.Fatalf("round trip: %v %q", err, decoded.ID)
	}
	if err := json.Unmarshal([]byte(`{"ID":"x"}`), &decoded); err == nil {
		t.Fatal("invalid id accepted")
	}
}
