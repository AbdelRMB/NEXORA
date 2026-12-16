package process

import (
	"bufio"
	"context"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"testing"
	"time"
	"unicode/utf16"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

const helperEnv = "NEXORA_PROCESS_HELPER"

// The test binary doubles as the program under test: with helperEnv set it
// runs one of the behaviours below instead of the tests.
func TestMain(m *testing.M) {
	if mode := os.Getenv(helperEnv); mode != "" {
		os.Exit(helper(mode, os.Args[1:]))
	}
	os.Exit(m.Run())
}

func helper(mode string, args []string) int {
	switch mode {
	case "echo":
		fmt.Println(strings.Join(args, "|"))
		fmt.Fprintln(os.Stderr, "err:"+os.Getenv("NEXORA_TEST_VAR"))
		return 0
	case "exit":
		code, _ := strconv.Atoi(args[0])
		return code
	case "sleep":
		time.Sleep(time.Minute)
		return 0
	case "flood":
		chunk := strings.Repeat("x", 1024)
		for {
			fmt.Print(chunk)
		}
	case "utf16":
		units := utf16.Encode([]rune("héllo\r\n"))
		out := []byte{0xFF, 0xFE}
		for _, u := range units {
			out = append(out, byte(u), byte(u>>8))
		}
		_, _ = os.Stdout.Write(out)
		return 0
	case "touch":
		wd, _ := os.Getwd()
		_ = os.WriteFile(args[0], []byte(wd+"|"+os.Getenv("ELECTRON_RUN_AS_NODE")), 0o600)
		return 0
	case "readline":
		line, _ := bufio.NewReader(os.Stdin).ReadString('\n')
		fmt.Printf("got:%s\n", strings.TrimSpace(line))
		return 3
	case "bulk":
		mb, _ := strconv.Atoi(args[0])
		line := strings.Repeat("0123456789abcdef", 7) + "\r\n" // 114 bytes
		w := bufio.NewWriterSize(os.Stdout, 64<<10)
		for written := 0; written < mb<<20; written += len(line) {
			_, _ = w.WriteString(line)
		}
		_ = w.Flush()
		fmt.Println("END")
		return 0
	case "spawn":
		child := exec.Command(os.Args[0]) //nolint:gosec // test helper
		child.Env = append(os.Environ(), helperEnv+"=sleep")
		if err := child.Start(); err != nil {
			return 2
		}
		fmt.Println(child.Process.Pid)
		time.Sleep(time.Minute)
		return 0
	}
	return 99
}

func helperCmd(mode string, args ...string) Cmd {
	return Cmd{Program: os.Args[0], Args: args, Env: map[string]string{helperEnv: mode}}
}

func TestRunCapturesOutput(t *testing.T) {
	r := NewRunner(nil)
	c := helperCmd("echo", "a b", `"quoted"`, "--", "C:\\path with space")
	c.Env["NEXORA_TEST_VAR"] = "ok"
	var lines []string
	c.OnLine = func(s Stream, line string) { lines = append(lines, fmt.Sprint(s, line)) }
	res, err := r.Run(context.Background(), c)
	if err != nil {
		t.Fatal(err)
	}
	want := `a b|"quoted"|--|C:\path with space`
	if strings.TrimSpace(res.Stdout) != want || strings.TrimSpace(res.Stderr) != "err:ok" || res.ExitCode != 0 {
		t.Fatalf("got %+v", res)
	}
	if len(lines) != 2 {
		t.Fatalf("streamed lines %v", lines)
	}
}

func TestRunNonZeroExit(t *testing.T) {
	res, err := NewRunner(nil).Run(context.Background(), helperCmd("exit", "3"))
	if core.CodeOf(err) != core.CodeProcessFailed || res.ExitCode != 3 {
		t.Fatalf("got %v %+v", err, res)
	}
}

func TestRunTimeout(t *testing.T) {
	c := helperCmd("sleep")
	c.Timeout = 300 * time.Millisecond
	start := time.Now()
	_, err := NewRunner(nil).Run(context.Background(), c)
	if core.CodeOf(err) != core.CodeProcessTimeout {
		t.Fatalf("got %v", err)
	}
	if time.Since(start) > 10*time.Second {
		t.Fatal("timeout not enforced")
	}
}

func TestRunOutputLimit(t *testing.T) {
	c := helperCmd("flood")
	c.MaxOutput = 64 << 10
	res, err := NewRunner(nil).Run(context.Background(), c)
	if core.CodeOf(err) != core.CodeProcessOutputTooLarge {
		t.Fatalf("got %v", err)
	}
	if len(res.Stdout) > c.MaxOutput {
		t.Fatalf("captured %d bytes", len(res.Stdout))
	}
}

func TestRunUTF16(t *testing.T) {
	c := helperCmd("utf16")
	c.Encoding = UTF16LE
	res, err := NewRunner(nil).Run(context.Background(), c)
	if err != nil || res.Stdout != "héllo\r\n" {
		t.Fatalf("got %q %v", res.Stdout, err)
	}
}

func TestCancelKillsTheWholeTree(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	pidCh := make(chan int, 1)
	c := helperCmd("spawn")
	c.OnLine = func(s Stream, line string) {
		if pid, err := strconv.Atoi(strings.TrimSpace(line)); err == nil && s == Stdout {
			pidCh <- pid
			cancel()
		}
	}
	done := make(chan error, 1)
	go func() {
		_, err := NewRunner(nil).Run(ctx, c)
		done <- err
	}()
	var child int
	select {
	case child = <-pidCh:
	case <-time.After(20 * time.Second):
		t.Fatal("child pid not received")
	}
	select {
	case err := <-done:
		if core.CodeOf(err) != core.CodeCancelled {
			t.Fatalf("got %v", err)
		}
	case <-time.After(20 * time.Second):
		t.Fatal("Run did not return after cancellation")
	}
	deadline := time.Now().Add(5 * time.Second)
	for processAlive(child) {
		if time.Now().After(deadline) {
			t.Fatalf("child process %d survived the cancellation", child)
		}
		time.Sleep(50 * time.Millisecond)
	}
}

func TestLookPath(t *testing.T) {
	r := NewRunner(nil)
	if _, err := r.LookPath("nexora-program-that-does-not-exist"); core.CodeOf(err) != core.CodeProcessNotFound {
		t.Fatalf("got %v", err)
	}
	if _, err := r.LookPath("dir/prog"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("relative path with separator accepted: %v", err)
	}
	if runtime.GOOS == "windows" {
		// A program found only in the current directory is refused.
		dir := t.TempDir()
		if err := os.WriteFile(filepath.Join(dir, "nexoraplanted.exe"), []byte("MZ"), 0o600); err != nil {
			t.Fatal(err)
		}
		t.Chdir(dir)
		if _, err := r.LookPath("nexoraplanted"); core.CodeOf(err) != core.CodeProcessNotFound {
			t.Fatalf("program in current directory accepted: %v", err)
		}
	}
	first, err := r.LookPath(os.Args[0])
	if err != nil {
		t.Fatal(err)
	}
	second, _ := r.LookPath(os.Args[0])
	if first != second {
		t.Fatal("cache")
	}
}

func TestCleanEnv(t *testing.T) {
	t.Setenv("NEXORA_LEAK", "x")
	env := strings.Join(buildEnv(true, map[string]string{"ADDED": "1"}), "\n")
	if strings.Contains(env, "NEXORA_LEAK") || !strings.Contains(env, "ADDED=1") {
		t.Fatalf("env %s", env)
	}
}

func TestDecodeInvalidUTF8(t *testing.T) {
	if got := decode([]byte{'a', 0xff, 'b'}, UTF8); got != "a\uFFFDb" {
		t.Fatalf("got %q", got)
	}
}
