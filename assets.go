// Package devworkspace exposes the files embedded at the repository root.
//
// Go's embed directive cannot reference parent directories, so the frontend
// build output is embedded here and handed to the application by
// cmd/devworkspace.
package devworkspace

import "embed"

// FrontendAssets holds the production build of the frontend (frontend/dist).
//
//go:embed all:frontend/dist
var FrontendAssets embed.FS
