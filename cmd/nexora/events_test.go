package main

import (
	"slices"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/app"
)

func TestEveryUIEventIsRegistered(t *testing.T) {
	names := app.UIEventNames()
	if len(names) != len(registeredUIEvents) {
		t.Fatalf("%d forwarded events, %d registered", len(names), len(registeredUIEvents))
	}
	for _, name := range names {
		if !slices.Contains(registeredUIEvents, name) {
			t.Errorf("event %s is forwarded but not registered", name)
		}
	}
}
