package dto

// SettingDefinition describes a setting for the settings screen.
type SettingDefinition struct {
	Key             string   `json:"key"`
	Kind            string   `json:"kind"`
	Default         any      `json:"default"`
	Options         []string `json:"options,omitempty"`
	Min             int64    `json:"min,omitempty"`
	Max             int64    `json:"max,omitempty"`
	Category        string   `json:"category"`
	Hidden          bool     `json:"hidden,omitempty"`
	RequiresRestart bool     `json:"requiresRestart,omitempty"`
}
