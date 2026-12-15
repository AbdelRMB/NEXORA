// Command tools installs the pinned binary tools of the project into
// .tools/bin. Every archive is verified against a SHA-256 checksum recorded
// here before anything is extracted.
//
// Usage: go run ./scripts/tools
package main

import (
	"archive/tar"
	"archive/zip"
	"bytes"
	"compress/gzip"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"log"
	"net/http"
	"os"
	"path"
	"path/filepath"
	"runtime"
	"strings"
	"time"
)

type tool struct {
	name    string
	version string
	// url and member use the placeholders {version}, {os}, {arch} and {ext}.
	url    string
	member string
	// ext is the archive format per operating system ("zip" or "tar.gz").
	ext       map[string]string
	checksums map[string]string // "goos/goarch" -> SHA-256 of the archive
}

var tools = []tool{
	{
		name:    "sqlc",
		version: "1.31.1",
		url:     "https://github.com/sqlc-dev/sqlc/releases/download/v{version}/sqlc_{version}_{os}_{arch}.zip",
		member:  "sqlc",
		ext:     map[string]string{"windows": "zip", "linux": "zip"},
		checksums: map[string]string{
			"windows/amd64": "352711fa7dcb05dcdfefca0ad71b2c9a74fd090f8d7fc609419de4cbc725429f",
			"linux/amd64":   "d2d86390f06189f090ec651d9cb56e4181dc00edbcd7ef2e45bc8561c2d76e7d",
		},
	},
	{
		name:    "golangci-lint",
		version: "2.16.0",
		url:     "https://github.com/golangci/golangci-lint/releases/download/v{version}/golangci-lint-{version}-{os}-{arch}.{ext}",
		member:  "golangci-lint-{version}-{os}-{arch}/golangci-lint",
		ext:     map[string]string{"windows": "zip", "linux": "tar.gz"},
		checksums: map[string]string{
			"windows/amd64": "56481aba18cd0c47d93598c85e369090375e83c0ee1da0b4e08f381d6cec8219",
			"linux/amd64":   "9bb2f6f4a1d527a30f4dbf185efcb6435e86578f3bef62eb0a476467ca15e758",
		},
	},
}

func main() {
	log.SetFlags(0)
	binDir := filepath.Join(".tools", "bin")
	if err := os.MkdirAll(binDir, 0o750); err != nil {
		log.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Minute)
	defer cancel()

	for _, t := range tools {
		if err := install(ctx, t, binDir); err != nil {
			log.Fatalf("%s: %v", t.name, err)
		}
	}
}

func install(ctx context.Context, t tool, binDir string) error {
	exe := t.name
	if runtime.GOOS == "windows" {
		exe += ".exe"
	}
	target := filepath.Join(binDir, exe)
	stamp := target + ".version"
	if current, err := os.ReadFile(stamp); err == nil && string(current) == t.version { //nolint:gosec // fixed path
		log.Printf("%s %s already installed", t.name, t.version)
		return nil
	}

	platform := runtime.GOOS + "/" + runtime.GOARCH
	want, ok := t.checksums[platform]
	if !ok {
		return fmt.Errorf("no pinned build for %s; install it manually", platform)
	}
	ext := t.ext[runtime.GOOS]
	expand := strings.NewReplacer("{version}", t.version, "{os}", runtime.GOOS, "{arch}", runtime.GOARCH, "{ext}", ext).Replace
	url := expand(t.url)

	log.Printf("downloading %s", url)
	archive, err := download(ctx, url)
	if err != nil {
		return err
	}
	sum := sha256.Sum256(archive)
	if got := hex.EncodeToString(sum[:]); got != want {
		return fmt.Errorf("checksum mismatch: got %s, want %s", got, want)
	}

	member := expand(t.member)
	if runtime.GOOS == "windows" {
		member += ".exe"
	}
	binary, err := extract(archive, ext, member)
	if err != nil {
		return err
	}
	if err := os.WriteFile(target, binary, 0o750); err != nil { //nolint:gosec // executable tool
		return err
	}
	log.Printf("installed %s %s -> %s", t.name, t.version, target)
	return os.WriteFile(stamp, []byte(t.version), 0o600)
}

func download(ctx context.Context, url string) ([]byte, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close() //nolint:errcheck // body fully read below
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("GET %s: %s", url, resp.Status)
	}
	return io.ReadAll(io.LimitReader(resp.Body, 512<<20))
}

func extract(archive []byte, ext, member string) ([]byte, error) {
	if ext == "zip" {
		reader, err := zip.NewReader(bytes.NewReader(archive), int64(len(archive)))
		if err != nil {
			return nil, err
		}
		for _, f := range reader.File {
			if path.Clean(f.Name) == member {
				rc, err := f.Open()
				if err != nil {
					return nil, err
				}
				defer rc.Close() //nolint:errcheck // read-only
				return io.ReadAll(io.LimitReader(rc, 512<<20))
			}
		}
		return nil, fmt.Errorf("%s not found in archive", member)
	}

	gz, err := gzip.NewReader(bytes.NewReader(archive))
	if err != nil {
		return nil, err
	}
	tr := tar.NewReader(gz)
	for {
		header, err := tr.Next()
		if errors.Is(err, io.EOF) {
			return nil, fmt.Errorf("%s not found in archive", member)
		}
		if err != nil {
			return nil, err
		}
		if path.Clean(header.Name) == member {
			return io.ReadAll(io.LimitReader(tr, 512<<20))
		}
	}
}
