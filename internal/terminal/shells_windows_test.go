package terminal

import (
	"context"
	"encoding/binary"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
	"unicode/utf16"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

func touch(t *testing.T, path string) string {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte("MZ"), 0o600); err != nil {
		t.Fatal(err)
	}
	return path
}

// fakeComputer lays out a Windows installation in a temporary folder.
func fakeComputer(t *testing.T, files ...string) (*Detector, string) {
	t.Helper()
	root := t.TempDir()
	for _, f := range files {
		touch(t, filepath.Join(root, f))
	}
	env := map[string]string{
		"SystemRoot":   filepath.Join(root, "Windows"),
		"ProgramFiles": filepath.Join(root, "Program Files"),
		"LOCALAPPDATA": filepath.Join(root, "AppData"),
		"ComSpec":      filepath.Join(root, `Windows\System32\cmd.exe`),
	}
	d := &Detector{sys: system{
		getenv:         func(k string) string { return env[k] },
		lookPath:       func(string) (string, error) { return "", errors.New("not found") },
		gitInstallPath: func() string { return "" },
		fileVersion:    func(string) string { return "7.4.6" },
		wslDistros:     func(context.Context) []string { return nil },
	}}
	return d, root
}

func ids(shells []Shell) string {
	var out []string
	for _, s := range shells {
		id := s.ID
		if s.Default {
			id += "*"
		}
		out = append(out, id)
	}
	return strings.Join(out, ",")
}

func TestDetectShells(t *testing.T) {
	d, root := fakeComputer(t,
		`Program Files\PowerShell\7\pwsh.exe`,
		`Windows\System32\WindowsPowerShell\v1.0\powershell.exe`,
		`Windows\System32\cmd.exe`,
		`Windows\System32\wsl.exe`,
		`Git\bin\bash.exe`,
	)
	d.sys.gitInstallPath = func() string { return filepath.Join(root, "Git") }
	d.sys.wslDistros = func(context.Context) []string { return []string{"Ubuntu"} }
	shells := d.Detect(context.Background(), CustomShell{})
	if got := ids(shells); got != "pwsh*,powershell,cmd,gitbash,wsl:Ubuntu" {
		t.Fatalf("shells %s", got)
	}
	if shells[0].Version != "7.4.6" || shells[0].Args[0] != "-NoLogo" {
		t.Errorf("pwsh %+v", shells[0])
	}
	if strings.Join(shells[3].Args, " ") != "--login -i" || !strings.HasPrefix(shells[3].Path, root) {
		t.Errorf("Git Bash %+v", shells[3])
	}
	if strings.Join(shells[4].Args, " ") != "-d Ubuntu" || shells[4].Distro != "Ubuntu" {
		t.Errorf("WSL %+v", shells[4])
	}
}

func TestDetectFallbacks(t *testing.T) {
	// No PowerShell 7, no ComSpec file: Windows PowerShell is the default and
	// cmd.exe is found in System32; Git Bash in Program Files.
	d, _ := fakeComputer(t,
		`Windows\System32\WindowsPowerShell\v1.0\powershell.exe`,
		`Windows\System32\cmd.exe`,
		`Program Files\Git\bin\bash.exe`,
	)
	if got := ids(d.Detect(context.Background(), CustomShell{})); got != "powershell*,cmd,gitbash" {
		t.Errorf("shells %s", got)
	}
	// PowerShell 7 from the Microsoft Store.
	d, _ = fakeComputer(t, `AppData\Microsoft\WindowsApps\pwsh.exe`)
	if got := ids(d.Detect(context.Background(), CustomShell{})); got != "pwsh*" {
		t.Errorf("shells %s", got)
	}
}

func TestDetectCustomShell(t *testing.T) {
	d, root := fakeComputer(t, `Windows\System32\cmd.exe`, `tools\nu.exe`, `tools\script.bat`)
	nu := filepath.Join(root, `tools\nu.exe`)
	cases := []struct {
		custom CustomShell
		code   core.ErrorCode
		args   string
	}{
		{CustomShell{Path: nu, Args: `--login "my config"`}, "", "--login|my config"},
		{CustomShell{Path: `tools\nu.exe`}, core.CodePathInvalid, ""},
		{CustomShell{Path: filepath.Join(root, `tools\script.bat`)}, core.CodePathInvalid, ""},
		{CustomShell{Path: filepath.Join(root, `tools\missing.exe`)}, core.CodePathNotFound, ""},
		{CustomShell{Path: nu, Args: "a\x00b"}, core.CodeInvalidArgument, ""},
	}
	for _, c := range cases {
		shells := d.Detect(context.Background(), c.custom)
		custom := shells[len(shells)-1]
		if custom.ID != "custom" || custom.ErrorCode != c.code || strings.Join(custom.Args, "|") != c.args {
			t.Errorf("%+v: got %+v", c.custom, custom)
		}
	}
}

func TestParseWSLList(t *testing.T) {
	out := "\ufeffUbuntu-24.04\r\ndocker-desktop\r\n\r\nDebian\r\nbad name\r\nDebian\r\n-d\r\n"
	if got := strings.Join(parseWSLList(out), ","); got != "Ubuntu-24.04,Debian" {
		t.Errorf("got %s", got)
	}
}

func TestParseAppExecLink(t *testing.T) {
	var units []uint16
	for _, s := range []string{
		"Microsoft.PowerShell_8wekyb3d8bbwe", "Microsoft.PowerShell_8wekyb3d8bbwe!App",
		`C:\Program Files\WindowsApps\Microsoft.PowerShell_7.7.1.0_x64__8wekyb3d8bbwe\pwsh.exe`, "0",
	} {
		units = append(units, utf16.Encode([]rune(s))...)
		units = append(units, 0)
	}
	data := binary.LittleEndian.AppendUint32(nil, ioReparseTagAppExecLink)
	data = binary.LittleEndian.AppendUint16(data, uint16(4+2*len(units))) //nolint:gosec // test
	data = append(data, 0, 0, 3, 0, 0, 0)
	for _, u := range units {
		data = binary.LittleEndian.AppendUint16(data, u)
	}
	target := parseAppExecLink(data)
	if packageVersion(target) != "7.7.1" {
		t.Errorf("target %q, version %q", target, packageVersion(target))
	}
	if parseAppExecLink([]byte{1, 2, 3}) != "" || packageVersion(`C:\tools\pwsh.exe`) != "" {
		t.Error("invalid data accepted")
	}
}

// TestRealCmdSession runs cmd.exe through the whole chain: detection,
// pseudo terminal, session, stream protocol.
func TestRealCmdSession(t *testing.T) {
	runner := process.NewRunner(nil)
	m := NewManager(NewDetector(runner, nil), core.SystemClock{}, nil, func() CustomShell { return CustomShell{} })
	t.Cleanup(m.CloseAll)
	s, err := m.Start(context.Background(), "cmd", "", 100, 30)
	if err != nil {
		t.Fatal(err)
	}
	conn := newFakeConn()
	go m.Serve(conn)
	conn.in <- append([]byte{FrameOpen}, s.ID...)
	conn.in <- append([]byte{FrameInput}, "echo nexora-%TERM%\r"...)
	waitUntil(t, "echo", func() bool { out, _ := conn.output(); return strings.Contains(out, "nexora-xterm-256color") })
	conn.in <- append([]byte{FrameInput}, "exit 7\r"...)
	deadline := time.Now().Add(20 * time.Second)
	for {
		if _, code := conn.output(); code == 7 {
			break
		}
		if time.Now().After(deadline) {
			out, code := conn.output()
			t.Fatalf("exit code %d, output %q", code, out)
		}
		time.Sleep(10 * time.Millisecond)
	}
	close(conn.in)
}
