//go:build !dev

package platform

// LoadDevEnv does nothing in release builds: configuration is injected at
// build time with -ldflags and never read from a .env file.
func LoadDevEnv() error {
	return nil
}
