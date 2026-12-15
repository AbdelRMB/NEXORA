// Package app contains the services bound to the frontend through Wails.
//
// Each service validates its input, calls the domain packages and converts
// results to DTOs (package dto) and errors to codes. Services contain no
// business logic and expose no generic method such as reading an arbitrary
// file or running an arbitrary command.
//
// Allowed internal dependencies: every package except cmd.
package app
