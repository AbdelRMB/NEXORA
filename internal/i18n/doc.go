// Package i18n translates the few texts that the backend shows outside the
// WebView (system notifications, native menus and dialogs).
//
// It reads the same JSON files as the frontend (frontend/src/locales), so
// there is a single source for every translation. Everything else is
// translated by the frontend: the backend returns codes and parameters.
//
// Allowed internal dependencies: none.
package i18n
