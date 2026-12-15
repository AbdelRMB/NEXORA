package settings

import "regexp"

// Keys of the settings owned by the application core.
const (
	KeyLanguage     = "general.language"
	KeyTheme        = "appearance.theme"
	KeyAccent       = "appearance.accent"
	KeyReduceMotion = "appearance.reduceMotion"
	KeyLogLevel     = "advanced.logLevel"
)

// DefaultAccent is the default accent colour (indigo).
const DefaultAccent = "#5b5bd6"

// CoreDefinitions returns the settings of the application core.
func CoreDefinitions() []Definition {
	return []Definition{
		{
			Key: KeyLanguage, Kind: Enum, Default: "system", Category: "general",
			// en-XA is the pseudo-localisation used to test translations.
			Options: []string{"system", "en", "fr", "en-XA"},
		},
		{Key: KeyTheme, Kind: Enum, Default: "system", Options: []string{"system", "dark", "light"}, Category: "appearance"},
		{Key: KeyAccent, Kind: String, Default: DefaultAccent, Pattern: regexp.MustCompile(`^#[0-9a-fA-F]{6}$`), Category: "appearance"},
		{Key: KeyReduceMotion, Kind: Bool, Default: false, Category: "appearance"},
		{Key: KeyLogLevel, Kind: Enum, Default: "info", Options: []string{"debug", "info", "warn", "error"}, Category: "advanced"},
	}
}
