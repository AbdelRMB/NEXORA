package platform

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
)

// AppDirName is the folder name used under the user's configuration and
// cache directories.
const AppDirName = "NEXORA"

// EnvDataDir overrides every application directory when set. It is meant to
// isolate development data from the installed application.
const EnvDataDir = "NEXORA_DATA_DIR"

// Paths lists the directories the application writes to.
type Paths struct {
	Data    string // database and window state
	Backups string // automatic database backups
	Logs    string // rotating log files
	Cache   string // disposable data (API cache, scan checkpoints)
}

// DatabaseFile returns the path of the SQLite database.
func (p Paths) DatabaseFile() string {
	return filepath.Join(p.Data, "nexora.db")
}

// ResolvePaths computes the application directories. getenv is injected so
// tests do not depend on the real environment.
//
// On Windows the defaults are %APPDATA%\NEXORA for data and backups and
// %LOCALAPPDATA%\NEXORA for logs and cache.
func ResolvePaths(getenv func(string) string) (Paths, error) {
	if dir := getenv(EnvDataDir); dir != "" {
		root, err := filepath.Abs(dir)
		if err != nil {
			return Paths{}, fmt.Errorf("resolve %s: %w", EnvDataDir, err)
		}
		return Paths{
			Data:    filepath.Join(root, "data"),
			Backups: filepath.Join(root, "backups"),
			Logs:    filepath.Join(root, "logs"),
			Cache:   filepath.Join(root, "cache"),
		}, nil
	}

	config, err := os.UserConfigDir()
	if err != nil {
		return Paths{}, fmt.Errorf("locate user config directory: %w", err)
	}
	cache, err := os.UserCacheDir()
	if err != nil {
		return Paths{}, fmt.Errorf("locate user cache directory: %w", err)
	}
	return Paths{
		Data:    filepath.Join(config, AppDirName, "data"),
		Backups: filepath.Join(config, AppDirName, "backups"),
		Logs:    filepath.Join(cache, AppDirName, "logs"),
		Cache:   filepath.Join(cache, AppDirName, "cache"),
	}, nil
}

// Ensure creates every directory, readable by the current user only.
func (p Paths) Ensure() error {
	var errs []error
	for _, dir := range []string{p.Data, p.Backups, p.Logs, p.Cache} {
		if err := os.MkdirAll(dir, 0o700); err != nil {
			errs = append(errs, fmt.Errorf("create %s: %w", dir, err))
		}
	}
	return errors.Join(errs...)
}

// WindowStateFile returns the path of the saved main window state.
func (p Paths) WindowStateFile() string {
	return filepath.Join(p.Data, "window.json")
}
