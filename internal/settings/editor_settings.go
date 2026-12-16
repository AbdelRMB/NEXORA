package settings

// Keys of the editor settings.
const (
	KeyEditorDefault = "editor.default"       // editors.Editor ID, empty: the first detected
	KeyEditorCustom  = "editor.customCommand" // custom command line with {path}, {file}, {line}, {column}
)

// EditorDefinitions returns the settings of the external editor.
func EditorDefinitions() []Definition {
	return []Definition{
		{Key: KeyEditorDefault, Kind: String, Default: "", MaxLength: 64, Category: "editor"},
		{Key: KeyEditorCustom, Kind: String, Default: "", MaxLength: 1024, Category: "editor"},
	}
}
