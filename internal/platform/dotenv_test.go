package platform

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestParseDotEnv(t *testing.T) {
	t.Parallel()

	input := `
# comment
NEXORA_LOG_LEVEL=debug
export NEXORA_DATA_DIR = "C:\dev data"
EMPTY=
QUOTED='a=b'
`
	got, err := ParseDotEnv(strings.NewReader(input))
	if err != nil {
		t.Fatal(err)
	}
	want := map[string]string{
		"NEXORA_LOG_LEVEL": "debug",
		"NEXORA_DATA_DIR":  `C:\dev data`,
		"EMPTY":            "",
		"QUOTED":           "a=b",
	}
	if len(got) != len(want) {
		t.Fatalf("got %v, want %v", got, want)
	}
	for key, value := range want {
		if got[key] != value {
			t.Errorf("%s = %q, want %q", key, got[key], value)
		}
	}
}

func TestParseDotEnvRejectsInvalidLine(t *testing.T) {
	t.Parallel()

	if _, err := ParseDotEnv(strings.NewReader("NOT_A_PAIR")); err == nil {
		t.Fatal("expected an error")
	}
}

func TestLoadDotEnvFileKeepsExistingVariables(t *testing.T) {
	path := filepath.Join(t.TempDir(), ".env")
	content := "NEXORA_TEST_KEEP=file\nNEXORA_TEST_NEW=file\n"
	if err := os.WriteFile(path, []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
	t.Setenv("NEXORA_TEST_KEEP", "process")
	t.Setenv("NEXORA_TEST_NEW", "")
	if err := os.Unsetenv("NEXORA_TEST_NEW"); err != nil {
		t.Fatal(err)
	}

	if err := loadDotEnvFile(path); err != nil {
		t.Fatal(err)
	}
	if got := os.Getenv("NEXORA_TEST_KEEP"); got != "process" {
		t.Errorf("existing variable overwritten: %q", got)
	}
	if got := os.Getenv("NEXORA_TEST_NEW"); got != "file" {
		t.Errorf("new variable = %q, want %q", got, "file")
	}
	if err := loadDotEnvFile(filepath.Join(t.TempDir(), "missing")); err != nil {
		t.Errorf("missing file: %v", err)
	}
}
