package process

import (
	"bytes"
	"io"
	"os"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"
)

// ptyOutput collects what a PTY prints.
type ptyOutput struct {
	mu   sync.Mutex
	buf  bytes.Buffer
	done chan struct{}
}

func readAll(p *PTY) *ptyOutput {
	o := &ptyOutput{done: make(chan struct{})}
	go func() {
		defer close(o.done)
		b := make([]byte, 32<<10)
		for {
			n, err := p.Read(b)
			o.mu.Lock()
			o.buf.Write(b[:n])
			o.mu.Unlock()
			if err != nil {
				return
			}
		}
	}()
	return o
}

func (o *ptyOutput) String() string {
	o.mu.Lock()
	defer o.mu.Unlock()
	return o.buf.String()
}

// waitFor waits until the output matches re.
func (o *ptyOutput) waitFor(t *testing.T, re *regexp.Regexp) []string {
	t.Helper()
	deadline := time.Now().Add(20 * time.Second)
	for time.Now().Before(deadline) {
		if m := re.FindStringSubmatch(o.String()); m != nil {
			return m
		}
		time.Sleep(20 * time.Millisecond)
	}
	t.Fatalf("output never matched %s: %q", re, o.String())
	return nil
}

func startHelperPTY(t *testing.T, mode string, args ...string) *PTY {
	t.Helper()
	dir, _ := os.Getwd()
	p, err := StartPTY(PTYCmd{
		Program: os.Args[0], Args: args, Dir: dir,
		Env:  map[string]string{helperEnv: mode, "TERM": "xterm-256color"},
		Cols: 120, Rows: 30,
	})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = p.Close() })
	return p
}

func waitDone(t *testing.T, p *PTY) {
	t.Helper()
	select {
	case <-p.Done():
	case <-time.After(20 * time.Second):
		t.Fatal("program did not end")
	}
}

func TestPTYOutputAndExitCode(t *testing.T) {
	p := startHelperPTY(t, "echo", "héllo", "wörld")
	out := readAll(p)
	waitDone(t, p)
	<-out.done
	if !strings.Contains(out.String(), "héllo|wörld") {
		t.Errorf("output %q", out.String())
	}
	if p.ExitCode() != 0 {
		t.Errorf("exit code %d", p.ExitCode())
	}
}

func TestPTYInput(t *testing.T) {
	p := startHelperPTY(t, "readline")
	out := readAll(p)
	if _, err := p.Write([]byte("ping\r")); err != nil {
		t.Fatal(err)
	}
	out.waitFor(t, regexp.MustCompile(`got:ping`))
	waitDone(t, p)
	if p.ExitCode() != 3 {
		t.Errorf("exit code %d, want 3", p.ExitCode())
	}
	// The pseudo console is freed once the program ended: resizing it then
	// must do nothing.
	if err := p.Resize(80, 20); err != nil {
		t.Errorf("resize after exit: %v", err)
	}
}

func TestPTYResize(t *testing.T) {
	p := startHelperPTY(t, "sleep")
	_ = readAll(p)
	if err := p.Resize(200, 50); err != nil {
		t.Fatal(err)
	}
	for _, size := range [][2]int{{0, 10}, {10, 0}, {MaxPTYSize + 1, 10}} {
		if err := p.Resize(size[0], size[1]); err == nil {
			t.Errorf("Resize(%v) accepted", size)
		}
	}
}

func TestPTYCloseKillsTheWholeTree(t *testing.T) {
	p := startHelperPTY(t, "spawn")
	out := readAll(p)
	m := out.waitFor(t, regexp.MustCompile(`(\d+)\r?\n`))
	child, _ := strconv.Atoi(m[1])
	if !processAlive(child) {
		t.Fatalf("child %d not running", child)
	}
	if err := p.Close(); err != nil {
		t.Fatal(err)
	}
	waitDone(t, p)
	deadline := time.Now().Add(5 * time.Second)
	for processAlive(child) || processAlive(p.Pid()) {
		if time.Now().After(deadline) {
			t.Fatalf("processes survived Close (shell %d, child %d)", p.Pid(), child)
		}
		time.Sleep(50 * time.Millisecond)
	}
}

func TestPTYRefusesInvalidCommands(t *testing.T) {
	dir, _ := os.Getwd()
	for name, c := range map[string]PTYCmd{
		"relative program": {Program: "cmd.exe", Dir: dir, Cols: 80, Rows: 24},
		"relative dir":     {Program: os.Args[0], Dir: ".", Cols: 80, Rows: 24},
		"missing program":  {Program: dir + `\missing.exe`, Dir: dir, Cols: 80, Rows: 24},
		"no size":          {Program: os.Args[0], Dir: dir},
		"NUL in argument":  {Program: os.Args[0], Args: []string{"a\x00b"}, Dir: dir, Cols: 80, Rows: 24},
	} {
		if p, err := StartPTY(c); err == nil {
			_ = p.Close()
			t.Errorf("%s: accepted", name)
		}
	}
}

func TestMergeEnv(t *testing.T) {
	got := mergeEnv([]string{"Path=a", "term=dumb", "B=1"}, map[string]string{"TERM": "xterm-256color"})
	want := []string{"B=1", "Path=a", "TERM=xterm-256color"}
	if strings.Join(got, ";") != strings.Join(want, ";") {
		t.Errorf("got %v, want %v", got, want)
	}
}

// TestPTYThroughput measures how fast output crosses the pseudo console
// (reported in the logs; run with -v). 16 MB keep the test short.
func TestPTYThroughput(t *testing.T) {
	if testing.Short() {
		t.Skip("measure")
	}
	const mb = 16
	p := startHelperPTY(t, "bulk", strconv.Itoa(mb))
	start := time.Now()
	n, _ := io.Copy(io.Discard, readerFunc(p.Read))
	elapsed := time.Since(start)
	waitDone(t, p)
	if n < mb<<20 {
		t.Fatalf("read %d bytes, want at least %d", n, mb<<20)
	}
	t.Logf("%d MB in %v: %.1f MB/s", mb, elapsed.Round(time.Millisecond), float64(n)/(1<<20)/elapsed.Seconds())
}

type readerFunc func([]byte) (int, error)

func (f readerFunc) Read(b []byte) (int, error) { return f(b) }
