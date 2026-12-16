package app

import (
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/platform"
)

func TestRescanReady(t *testing.T) {
	idle := platform.Activity{Power: platform.PowerAC, Idle: 10 * time.Minute}
	active := platform.Activity{Power: platform.PowerAC, Idle: 10 * time.Second}
	battery := platform.Activity{Power: platform.PowerBattery, Idle: time.Hour}
	unknown := platform.Activity{Power: platform.PowerUnknown}
	cases := []struct {
		name                       string
		a                          platform.Activity
		needIdle, needPower, scans bool
		want                       bool
	}{
		{"idle on mains", idle, true, true, false, true},
		{"user active", active, true, true, false, false},
		{"active, idle not required", active, false, true, false, true},
		{"on battery", battery, true, true, false, false},
		{"on battery, power not required", battery, true, false, false, true},
		{"unknown power counts as mains", unknown, false, true, false, true},
		{"a scan already runs", idle, true, true, true, false},
	}
	for _, tc := range cases {
		if got := rescanReady(tc.a, tc.needIdle, tc.needPower, tc.scans); got != tc.want {
			t.Errorf("%s: got %v, want %v", tc.name, got, tc.want)
		}
	}
}

func TestRegulate(t *testing.T) {
	busy := platform.Activity{Power: platform.PowerAC, Idle: time.Second}
	if r := regulate(busy, 0.9, true, true); r.pause || !r.slow {
		t.Errorf("busy computer: %+v", r)
	}
	if r := regulate(busy, 0.2, true, true); r.slow {
		t.Error("slowed down with a low load")
	}
	if r := regulate(busy, 0.9, true, false); r.slow {
		t.Error("slowed down while turned off")
	}
	away := platform.Activity{Power: platform.PowerAC, Idle: time.Hour}
	if r := regulate(away, 0.9, true, true); r.slow {
		t.Error("slowed down while the user is away")
	}
	battery := platform.Activity{Power: platform.PowerBattery, Idle: time.Hour}
	if r := regulate(battery, 0, true, true); !r.pause {
		t.Error("not paused on battery")
	}
	if r := regulate(battery, 0, false, true); r.pause {
		t.Error("paused on battery while turned off")
	}
}
