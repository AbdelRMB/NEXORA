package settings

import "regexp"

// Keys of the terminal settings.
const (
	KeyTerminalCustomShellPath = "terminal.customShellPath"
	KeyTerminalCustomShellArgs = "terminal.customShellArgs"
	KeyTerminalFontFamily      = "terminal.fontFamily"
	KeyTerminalFontSize        = "terminal.fontSize"
	KeyTerminalLineHeight      = "terminal.lineHeight"
	KeyTerminalCursorStyle     = "terminal.cursorStyle"
	KeyTerminalCursorBlink     = "terminal.cursorBlink"
	KeyTerminalCopyOnSelect    = "terminal.copyOnSelect"
	KeyTerminalRightClick      = "terminal.rightClick"
	KeyTerminalWarnPaste       = "terminal.warnMultilinePaste"
	// KeyTerminalDefaultShell is the shell of new terminals ("" : PowerShell
	// 7 when installed, otherwise Windows PowerShell).
	KeyTerminalDefaultShell = "terminal.defaultShell"
	// KeyTerminalMaxSessions bounds the terminals open at once.
	KeyTerminalMaxSessions = "terminal.maxSessions"
	// KeyTerminalScrollback is the output kept per terminal to redraw it, in
	// MB.
	KeyTerminalScrollback = "terminal.scrollbackMB"
	// KeyTerminalRestore reopens the terminals at startup; with
	// KeyTerminalRestoreContent their previous screen is shown, and with
	// KeyTerminalRunStartup the approved startup commands run again.
	KeyTerminalRestore        = "terminal.restore"
	KeyTerminalRestoreContent = "terminal.restoreContent"
	KeyTerminalRunStartup     = "terminal.runStartupOnRestore"
)

// fontFamilyPattern keeps a CSS font list free of characters that could end
// the declaration.
var fontFamilyPattern = regexp.MustCompile(`^[^;{}<>\\]*$`)

// TerminalDefinitions returns the settings of the terminal.
func TerminalDefinitions() []Definition {
	return []Definition{
		// Absolute path of a shell to offer besides the detected ones, and
		// its arguments (Windows command line syntax).
		{Key: KeyTerminalCustomShellPath, Kind: String, Default: "", MaxLength: 1024, Category: "terminal"},
		{Key: KeyTerminalCustomShellArgs, Kind: String, Default: "", MaxLength: 1024, Category: "terminal"},
		// Empty uses the font of the interface for code.
		{Key: KeyTerminalFontFamily, Kind: String, Default: "", MaxLength: 256, Pattern: fontFamilyPattern, Category: "terminal"},
		{Key: KeyTerminalFontSize, Kind: Int, Default: int64(13), Min: 8, Max: 32, Category: "terminal"},
		// Line height in percent of the font size.
		{Key: KeyTerminalLineHeight, Kind: Int, Default: int64(120), Min: 100, Max: 200, Category: "terminal"},
		{Key: KeyTerminalCursorStyle, Kind: Enum, Default: "block", Options: []string{"block", "bar", "underline"}, Category: "terminal"},
		{Key: KeyTerminalCursorBlink, Kind: Bool, Default: true, Category: "terminal"},
		{Key: KeyTerminalCopyOnSelect, Kind: Bool, Default: false, Category: "terminal"},
		// copyPaste copies the selection, or pastes without one.
		{Key: KeyTerminalRightClick, Kind: Enum, Default: "copyPaste", Options: []string{"copyPaste", "paste", "none"}, Category: "terminal"},
		{Key: KeyTerminalWarnPaste, Kind: Bool, Default: true, Category: "terminal"},
		{Key: KeyTerminalDefaultShell, Kind: String, Default: "", MaxLength: 128, Category: "terminal"},
		{Key: KeyTerminalMaxSessions, Kind: Int, Default: int64(50), Min: 1, Max: 100, Category: "terminal"},
		{Key: KeyTerminalScrollback, Kind: Int, Default: int64(2), Min: 1, Max: 16, Category: "terminal"},
		{Key: KeyTerminalRestore, Kind: Bool, Default: true, Category: "terminal"},
		{Key: KeyTerminalRestoreContent, Kind: Bool, Default: true, Category: "terminal"},
		{Key: KeyTerminalRunStartup, Kind: Bool, Default: false, Category: "terminal"},
	}
}
