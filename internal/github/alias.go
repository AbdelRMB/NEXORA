package github

import (
	"context"
	"strings"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// aliasTTL is how long a resolved alias is trusted.
const aliasTTL = 24 * time.Hour

// ResolveAliases resolves the SSH host aliases of the remotes
// ("git@github-work:owner/repo") with "ssh -G <alias>", which only reads the
// SSH configuration and never connects, and records their real host.
func ResolveAliases(ctx context.Context, runner *process.Runner, database *db.DB, clock core.Clock) error {
	hosts, err := database.Read().ListSSHAliasCandidates(ctx, clock.Now().Add(-aliasTTL).UnixMilli())
	if err != nil {
		return db.Err(err)
	}
	for _, host := range hosts {
		alias := host.String
		if !validAlias(alias) {
			continue
		}
		res, err := runner.Run(ctx, process.Cmd{Program: "ssh", Args: []string{"-G", "--", alias}, Timeout: 10 * time.Second, Category: "tools"})
		if err != nil {
			if core.CodeOf(err) == core.CodeProcessNotFound {
				return nil // no OpenSSH client
			}
			continue
		}
		hostname := parseHostname(res.Stdout)
		if hostname == "" {
			continue
		}
		if err := database.Tx(ctx, func(q *sqlc.Queries) error {
			return q.UpsertSSHAlias(ctx, sqlc.UpsertSSHAliasParams{Alias: alias, Hostname: hostname, CheckedAt: clock.Now().UnixMilli()})
		}); err != nil {
			return db.Err(err)
		}
	}
	return nil
}

func validAlias(s string) bool {
	if s == "" || len(s) > 64 || strings.HasPrefix(s, "-") {
		return false
	}
	for _, r := range s {
		if (r < 'a' || r > 'z') && (r < '0' || r > '9') && r != '-' && r != '_' {
			return false
		}
	}
	return true
}

// parseHostname reads the "hostname" line of "ssh -G".
func parseHostname(out string) string {
	for line := range strings.SplitSeq(out, "\n") {
		if k, v, ok := strings.Cut(strings.TrimSpace(line), " "); ok && strings.EqualFold(k, "hostname") {
			return strings.ToLower(strings.TrimSpace(v))
		}
	}
	return ""
}
