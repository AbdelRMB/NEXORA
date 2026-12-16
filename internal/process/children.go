package process

// ProcInfo is a running process.
type ProcInfo struct {
	PID    int
	Parent int
	Name   string // executable name, as the system reports it
}

// hostProcesses are the console hosts a pseudo terminal starts next to the
// shell: they are not programs the user runs.
var hostProcesses = map[string]bool{"conhost.exe": true, "openconsole.exe": true}

// Descendants returns the processes started, directly or not, by pid,
// without the console hosts. Unsupported systems return nil.
func Descendants(pid int) ([]ProcInfo, error) {
	all, err := snapshot()
	if err != nil || pid <= 0 {
		return nil, err
	}
	children := map[int][]ProcInfo{}
	for _, p := range all {
		if p.PID != p.Parent {
			children[p.Parent] = append(children[p.Parent], p)
		}
	}
	var out []ProcInfo
	seen := map[int]bool{pid: true}
	queue := []int{pid}
	for len(queue) > 0 {
		next := queue[0]
		queue = queue[1:]
		for _, c := range children[next] {
			if seen[c.PID] {
				continue
			}
			seen[c.PID] = true
			if !hostProcesses[lower(c.Name)] {
				out = append(out, c)
			}
			queue = append(queue, c.PID)
		}
	}
	return out, nil
}

func lower(s string) string {
	b := []byte(s)
	for i, c := range b {
		if c >= 'A' && c <= 'Z' {
			b[i] = c + 32
		}
	}
	return string(b)
}
