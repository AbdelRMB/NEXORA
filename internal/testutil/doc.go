// Package testutil holds the helpers shared by the tests: a migrated
// temporary database (testdb), synthetic folder trees for discovery
// (fstree) and real Git repositories (gitrepo). Only test files import it.
//
// Allowed internal dependencies: core, db, process.
package testutil
