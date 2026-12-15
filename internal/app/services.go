package app

import "reflect"

// BoundServiceTypes lists the type of every service bound to the frontend.
//
// cmd/nexora must bind exactly these services. The list feeds the IPC
// surface report in docs/SECURITY.md (go run ./scripts/ipcsurface), which is
// reviewed in every pull request.
func BoundServiceTypes() []reflect.Type {
	return []reflect.Type{
		reflect.TypeFor[*AppService](),
	}
}
