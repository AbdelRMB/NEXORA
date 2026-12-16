package platform

import (
	"testing"
	"time"
)

func TestCurrentActivity(t *testing.T) {
	a := CurrentActivity()
	if a.Power != PowerAC && a.Power != PowerBattery && a.Power != PowerUnknown {
		t.Errorf("power = %q", a.Power)
	}
	if a.Idle < 0 {
		t.Errorf("idle = %v", a.Idle)
	}
	t.Logf("%+v", a)
}

func TestCPUSampler(t *testing.T) {
	var c CPUSampler
	if c.Sample() != 0 {
		t.Error("first sample should be 0")
	}
	busyUntil := time.Now().Add(200 * time.Millisecond)
	for time.Now().Before(busyUntil) {
	}
	load := c.Sample()
	if load <= 0 || load > 1 {
		t.Errorf("load = %v", load)
	}
	t.Logf("load %.2f", load)
}
