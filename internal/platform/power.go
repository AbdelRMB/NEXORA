package platform

import "time"

// PowerSource is where the computer takes its power from.
type PowerSource string

// Power sources.
const (
	PowerAC      PowerSource = "ac"      // mains, or a desktop without battery
	PowerBattery PowerSource = "battery" // running on battery
	PowerUnknown PowerSource = "unknown"
)

// Activity is the state used to plan background work: power source and
// time since the last keyboard or mouse input.
type Activity struct {
	Power PowerSource
	// Idle is the time since the last input; 0 when unknown.
	Idle time.Duration
}

// OnBattery reports whether the computer is known to run on battery.
func (a Activity) OnBattery() bool { return a.Power == PowerBattery }

// CPUSampler measures the load of the whole system between two calls of
// Sample. It is not safe for concurrent use.
type CPUSampler struct {
	idle, total uint64
}

// Sample returns the share of time the processors were busy since the
// previous call (0 to 1); the first call, or an unknown load, returns 0.
func (c *CPUSampler) Sample() float64 {
	idle, total, ok := systemTimes()
	if !ok {
		return 0
	}
	prevIdle, prevTotal := c.idle, c.total
	c.idle, c.total = idle, total
	if prevTotal == 0 || total <= prevTotal {
		return 0
	}
	busy := 1 - float64(idle-prevIdle)/float64(total-prevTotal)
	return min(max(busy, 0), 1)
}
