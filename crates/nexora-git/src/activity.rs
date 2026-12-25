//! The commits of the user, day by day.

use std::collections::BTreeMap;

use nexora_core::clock::days_from_civil;
use nexora_core::{AppError, CancelToken};

use crate::exec::{Command, Git, OpKind};

/// Days since 1970 of a `YYYY-MM-DD` date.
fn day_of(text: &str) -> Option<i64> {
    let mut parts = text.splitn(3, '-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| days_from_civil(year, month, day))
}

/// The private addresses of GitHub: `login@` or `123+login@`.
fn is_no_reply_of(email: &str, login: &str) -> bool {
    let company = nexora_core::github_host::current().no_reply();
    let domains = ["users.noreply.github.com", company.as_str()];
    let name = domains
        .iter()
        .find_map(|d| email.strip_suffix(d)?.strip_suffix('@'));
    let Some(name) = name else {
        return false;
    };
    !login.is_empty() && name.rsplit('+').next() == Some(login)
}

/// Whether a commit address is one of the user: an address known, or the
/// private one of a GitHub login. The case does not count.
#[must_use]
pub fn is_mine(email: &str, emails: &[String], logins: &[String]) -> bool {
    let email = email.trim().to_lowercase();
    !email.is_empty()
        && (emails.iter().any(|e| e.trim().to_lowercase() == email)
            || logins.iter().any(|l| is_no_reply_of(&email, &l.to_lowercase())))
}

/// Reads lines of `date NUL address`: the commits of the user by day.
#[must_use]
pub fn parse_activity(output: &str, emails: &[String], logins: &[String]) -> BTreeMap<i64, u64> {
    let mut days = BTreeMap::new();
    for line in output.lines() {
        let Some((date, email)) = line.split_once('\0') else {
            continue;
        };
        if let Some(day) = day_of(date).filter(|_| is_mine(email, emails, logins)) {
            *days.entry(day).or_default() += 1;
        }
    }
    days
}

impl Git {
    /// The commits the local branches point to, one per line: unchanged,
    /// their history is too.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn branch_tips(&self, dir: &str, cancel: &CancelToken) -> Result<String, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["for-each-ref", "--format=%(objectname)", "refs/heads"],
        );
        Ok(self.run(&c, cancel)?.stdout_text().trim().to_string())
    }

    /// Every reference and the commit it points to: unchanged, the
    /// history, the branches and the tags are too.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn all_refs(&self, dir: &str, cancel: &CancelToken) -> Result<String, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["for-each-ref", "--format=%(objectname) %(refname)"],
        );
        Ok(self.run(&c, cancel)?.stdout_text())
    }

    /// The commits of the user on the local branches during the last
    /// `days` days, by day of the computer (days since 1970). Merges are
    /// left out.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn activity(
        &self,
        dir: &str,
        days: u32,
        (emails, logins): (&[String], &[String]),
        cancel: &CancelToken,
    ) -> Result<BTreeMap<i64, u64>, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &[
                "log",
                "--branches",
                "--no-merges",
                "--date=short-local",
                "--format=%ad%x00%ae",
            ],
        )
        .arg(format!("--since={days}.days.ago"))
        .max_output(64 << 20);
        Ok(parse_activity(
            &self.run(&c, cancel)?.stdout_text(),
            emails,
            logins,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_commits_of_the_user_count() {
        let emails = ["Me@Example.com".to_string()];
        let logins = ["Octo".to_string()];
        let out = "2026-03-01\0me@example.com\n2026-03-01\x001+octo@users.noreply.github.com\n\
                   2026-03-01\0other@example.com\n2026-02-28\0octo@users.noreply.github.com\n\
                   2026-02-28\x001+notocto@users.noreply.github.com\nbad\n2026-13-01\0me@example.com\n";
        let march = days_from_civil(2026, 3, 1);
        assert_eq!(
            parse_activity(out, &emails, &logins),
            BTreeMap::from([(march - 1, 1), (march, 2)])
        );
        assert!(!is_mine("", &[String::new()], &[String::new()]));
        assert!(!is_mine("@users.noreply.github.com", &[], &[String::new()]));
    }
}
