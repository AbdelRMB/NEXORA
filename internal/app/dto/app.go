// Package dto contains the data transfer objects exchanged with the frontend.
//
// Bound services return these types only, never internal domain structures,
// so that the IPC contract stays explicit and stable.
package dto

// AppInfo describes the running application.
type AppInfo struct {
	Version   string   `json:"version"`
	Commit    string   `json:"commit"`
	OS        string   `json:"os"`
	Arch      string   `json:"arch"`
	GoVersion string   `json:"goVersion"`
	Paths     AppPaths `json:"paths"`
}

// AppPaths lists the directories where the application stores its files.
type AppPaths struct {
	Data  string `json:"data"`
	Logs  string `json:"logs"`
	Cache string `json:"cache"`
}
