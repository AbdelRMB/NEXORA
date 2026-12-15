//go:build dev

package platform

// LoadDevEnv loads the .env file of the working directory. It only exists in
// development builds (build tag "dev"); release builds ignore .env files.
func LoadDevEnv() error {
	return loadDotEnvFile(".env")
}

// DevBuild reports whether this is a development build (build tag "dev").
const DevBuild = true
