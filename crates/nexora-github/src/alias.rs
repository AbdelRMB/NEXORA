//! SSH host aliases of the remotes (`git@github-work:owner/repo`).

use std::time::Duration;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode};
use nexora_db::queries::github as q;
use nexora_db::{Db, DbResultExt};
use nexora_process::{Cmd, Runner};

/// How long a resolved alias is trusted.
const ALIAS_TTL: i64 = 24 * 3600 * 1000;

/// Whether `s` may be an SSH alias passed to `ssh -G`.
#[must_use]
pub fn valid_alias(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && !s.starts_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// The `hostname` line of `ssh -G`, lower case; empty when missing.
#[must_use]
pub fn parse_hostname(out: &str) -> String {
    out.lines()
        .filter_map(|line| line.trim().split_once(' '))
        .find(|(k, _)| k.eq_ignore_ascii_case("hostname"))
        .map_or_else(String::new, |(_, v)| v.trim().to_lowercase())
}

/// Resolves the aliases of the remotes with `ssh -G <alias>`, which only
/// reads the SSH configuration and never connects, and records their real
/// host. Does nothing without an OpenSSH client.
///
/// # Errors
///
/// Database errors.
pub fn resolve_aliases(runner: &Runner, db: &Db, clock: &dyn Clock) -> Result<(), AppError> {
    let since = unix_millis(clock.now()).saturating_sub(ALIAS_TTL);
    let hosts = db.read(|c| q::list_ssh_alias_candidates(c, since).db())?;
    for alias in hosts.into_iter().flatten().filter(|a| valid_alias(a)) {
        let cmd = Cmd::new("ssh")
            .args(["-G", "--", alias.as_str()])
            .timeout(Duration::from_secs(10))
            .category("tools");
        let out = match runner.run(cmd) {
            Ok(out) => out,
            Err(e) => {
                if AppError::from(e).code() == ErrorCode::ProcessNotFound {
                    return Ok(());
                }
                continue;
            }
        };
        let hostname = parse_hostname(&out.stdout_text());
        if hostname.is_empty() {
            continue;
        }
        let p = q::UpsertSSHAliasParams {
            alias,
            hostname,
            checked_at: unix_millis(clock.now()),
        };
        db.write(|tx| q::upsert_ssh_alias(tx, &p).db())?;
    }
    Ok(())
}
