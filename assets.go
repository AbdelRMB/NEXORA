// Package nexora exposes the files embedded at the repository root.
//
// Go's embed directive cannot reference parent directories, so the frontend
// build output is embedded here and handed to the application by
// cmd/nexora.
package nexora

import "embed"

// FrontendAssets holds the production build of the frontend (frontend/dist).
//
//go:embed all:frontend/dist
var FrontendAssets embed.FS

// Locales holds the translation files shared by the frontend and the
// backend (internal/i18n), one folder per language.
//
//go:embed frontend/src/locales
var Locales embed.FS
