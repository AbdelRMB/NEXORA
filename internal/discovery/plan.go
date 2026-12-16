package discovery

import (
	"cmp"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"runtime"
	"slices"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// VolumeState is a volume known to discovery: what the system reports now,
// merged with what the database remembers.
type VolumeState struct {
	ID       string
	Volume   platform.Volume
	SSD      *bool // nil when unknown
	Included bool
	Present  bool // mounted and readable now
	// LastScannedAt is when a scan last walked the whole volume
	// (milliseconds since the epoch, 0 if never).
	LastScannedAt int64
}

// Root is one folder of a scan plan.
type Root struct {
	Path     string
	VolumeID string // empty for a folder outside every known volume
	// Skip lists folders scanned as their own root in the same run (the
	// user profile on the system volume).
	Skip        []string
	Concurrency int
	// Network is true on a network drive: each folder read has a timeout.
	Network bool
}

// Plan is the ordered list of folders a scan walks. Roots that share a
// volume are walked one after the other, volumes in parallel.
type Plan struct {
	Mode  Mode
	Roots []Root
}

// Hash identifies the plan and the exclusions it was built with.
func (p Plan) Hash(rules []Rule) string {
	h := sha256.New()
	fmt.Fprintln(h, p.Mode)
	for _, r := range p.Roots {
		fmt.Fprintln(h, r.Path, r.Skip)
	}
	for _, r := range rules {
		fmt.Fprintln(h, r.Kind, r.Pattern)
	}
	return hex.EncodeToString(h.Sum(nil))[:16]
}

// PlanInput is what a plan is built from.
type PlanInput struct {
	Options  Options
	Volumes  []VolumeState
	Selected []string // chosen folders, for ModeSelectedRoots
	Profile  string   // home folder of the user, scanned first
	Matcher  *Matcher
}

// BuildPlan computes the folders to walk.
//
// Full computer: every present and included volume; the user profile is
// scanned first, as its own root, because it holds most projects.
// Selected folders: the chosen folders, without the ones inside another
// chosen folder, a system folder or an exclusion added by the user.
func BuildPlan(in PlanInput) (Plan, error) {
	plan := Plan{Mode: in.Options.Mode}
	switch in.Options.Mode {
	case ModeFullComputer:
		plan.Roots = fullComputerRoots(in)
	case ModeSelectedRoots, ModeTargeted:
		plan.Roots = selectedRoots(in)
	default:
		return Plan{}, core.E(core.CodeInvalidArgument, nil, "field", "discovery.mode")
	}
	if len(plan.Roots) == 0 {
		return Plan{}, core.E(core.CodeDiscoveryNoRoots, nil)
	}
	for i := range plan.Roots {
		v := volumeOf(in.Volumes, plan.Roots[i].VolumeID)
		plan.Roots[i].Concurrency = concurrencyFor(in.Options.Concurrency, v)
		plan.Roots[i].Network = v != nil && v.Volume.Kind == platform.VolumeNetwork
	}
	return plan, nil
}

func fullComputerRoots(in PlanInput) []Root {
	var system, others []Root
	profileKey := ""
	if in.Profile != "" {
		if clean, err := pathguard.Clean(in.Profile); err == nil {
			profileKey = pathguard.Key(clean)
			in.Profile = clean
		}
	}
	var profileRoot *Root
	for _, v := range in.Volumes {
		if !v.Present || !v.Included {
			continue
		}
		root := Root{Path: v.Volume.Root, VolumeID: v.ID}
		if profileKey != "" && pathguard.Within(pathguard.Key(v.Volume.Root), profileKey) {
			if _, excluded := in.Matcher.Explain(in.Profile); !excluded {
				profileRoot = &Root{Path: in.Profile, VolumeID: v.ID}
				root.Skip = []string{profileKey}
			}
			system = append(system, root)
			continue
		}
		others = append(others, root)
	}
	var roots []Root
	if profileRoot != nil {
		roots = append(roots, *profileRoot)
	}
	roots = append(roots, others...)
	return append(roots, system...)
}

func selectedRoots(in PlanInput) []Root {
	type entry struct{ path, key string }
	var entries []entry
	for _, p := range in.Selected {
		clean, err := pathguard.Clean(p)
		if err != nil {
			continue
		}
		// A folder chosen by the user is scanned even inside a default
		// exclusion (caches); system folders and the user's own exclusions
		// still win.
		if rule, excluded := in.Matcher.Explain(clean); excluded && rule.Source != SourceDefault {
			continue
		}
		entries = append(entries, entry{clean, pathguard.Key(clean)})
	}
	// Shortest first, so that a parent comes before its children.
	slices.SortFunc(entries, func(a, b entry) int { return cmp.Compare(len(a.key), len(b.key)) })
	var kept []entry
	for _, e := range entries {
		if !slices.ContainsFunc(kept, func(k entry) bool { return pathguard.Within(k.key, e.key) }) {
			kept = append(kept, e)
		}
	}
	roots := make([]Root, 0, len(kept))
	for _, e := range kept {
		roots = append(roots, Root{Path: e.path, VolumeID: volumeIDFor(in.Volumes, e.key)})
	}
	slices.SortStableFunc(roots, func(a, b Root) int { return strings.Compare(a.VolumeID, b.VolumeID) })
	return roots
}

// volumeIDFor returns the volume holding the folder with key, preferring
// the deepest mount point.
func volumeIDFor(volumes []VolumeState, key string) string {
	best, bestLen := "", -1
	for _, v := range volumes {
		vk := pathguard.Key(v.Volume.Root)
		if pathguard.Within(vk, key) && len(vk) > bestLen {
			best, bestLen = v.ID, len(vk)
		}
	}
	return best
}

func volumeOf(volumes []VolumeState, id string) *VolumeState {
	for i := range volumes {
		if volumes[i].ID == id {
			return &volumes[i]
		}
	}
	return nil
}

// concurrencyFor picks the number of workers of a volume: several on an
// SSD, one on a hard disk (parallel reads make it seek), two otherwise.
func concurrencyFor(setting int, v *VolumeState) int {
	if setting > 0 {
		return setting
	}
	if v != nil && v.SSD != nil {
		if !*v.SSD {
			return 1
		}
		return max(2, min(4, runtime.NumCPU()/2))
	}
	return 2
}
