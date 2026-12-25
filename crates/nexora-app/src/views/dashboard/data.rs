//! What each widget shows, chosen from the catalogue already loaded: the
//! widgets never query anything themselves.

use nexora_projects::{Project, Source, Status};
use nexora_tasks::{Day, Task};

/// Rows of a list widget, at most.
pub const MAX_ROWS: usize = 12;

/// Why a repository needs attention, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Attention {
    /// Conflicts to resolve.
    Conflicts,
    /// Changes not committed.
    Changes,
    /// Commits to push.
    Ahead,
    /// Commits to pull.
    Behind,
}

fn shown(p: &Project) -> bool {
    p.status == Status::Active
}

/// Projects opened lately, last first.
#[must_use]
pub fn recent(projects: &[Project]) -> Vec<&Project> {
    let mut rows: Vec<&Project> = projects
        .iter()
        .filter(|p| shown(p) && p.last_opened_at > 0)
        .collect();
    rows.sort_by_key(|p| std::cmp::Reverse(p.last_opened_at));
    rows.truncate(MAX_ROWS);
    rows
}

/// Favorite projects, by name.
#[must_use]
pub fn favorites(projects: &[Project]) -> Vec<&Project> {
    let mut rows: Vec<&Project> = projects.iter().filter(|p| shown(p) && p.favorite).collect();
    rows.sort_by_key(|p| p.title().to_lowercase());
    rows
}

/// Projects modified lately, last first.
#[must_use]
pub fn modified(projects: &[Project]) -> Vec<&Project> {
    let mut rows: Vec<&Project> = projects
        .iter()
        .filter(|p| shown(p) && p.last_modified_at > 0)
        .collect();
    rows.sort_by_key(|p| std::cmp::Reverse(p.last_modified_at));
    rows.truncate(MAX_ROWS);
    rows
}

/// Projects modified in the last thirty days, last first.
#[must_use]
pub fn active(projects: &[Project], now: i64) -> Vec<&Project> {
    let since = now - nexora_monitoring::inventory::ACTIVE_DAYS * 86_400_000;
    let mut rows = modified(projects);
    rows.retain(|p| p.last_modified_at > since);
    rows
}

/// The most urgent reason for `project` to need attention.
#[must_use]
pub fn attention_of(project: &Project) -> Option<Attention> {
    let git = project.git.as_ref()?;
    if git.conflicts > 0 {
        Some(Attention::Conflicts)
    } else if git.staged + git.unstaged + git.untracked > 0 {
        Some(Attention::Changes)
    } else if git.has_ahead_behind && git.ahead > 0 {
        Some(Attention::Ahead)
    } else if git.has_ahead_behind && git.behind > 0 {
        Some(Attention::Behind)
    } else {
        None
    }
}

/// Repositories that need something, most urgent first, then by name.
#[must_use]
pub fn attention(projects: &[Project]) -> Vec<(&Project, Attention)> {
    let mut rows: Vec<(&Project, Attention)> = projects
        .iter()
        .filter(|p| shown(p))
        .filter_map(|p| attention_of(p).map(|a| (p, a)))
        .collect();
    rows.sort_by(|(a, ra), (b, rb)| {
        ra.cmp(rb)
            .then_with(|| a.title().to_lowercase().cmp(&b.title().to_lowercase()))
    });
    rows
}

/// The last commit of each repository, last first; with `author`, only
/// the commits of that name (case ignored).
#[must_use]
pub fn activity<'a>(projects: &'a [Project], author: Option<&str>) -> Vec<&'a Project> {
    let mut rows: Vec<&Project> = projects
        .iter()
        .filter(|p| shown(p))
        .filter(|p| {
            p.git.as_ref().is_some_and(|g| {
                g.last_commit_at > 0
                    && author.is_none_or(|a| !a.is_empty() && g.last_commit_author.eq_ignore_ascii_case(a))
            })
        })
        .collect();
    rows.sort_by_key(|p| std::cmp::Reverse(p.git.as_ref().map_or(0, |g| g.last_commit_at)));
    rows.truncate(MAX_ROWS);
    rows
}

/// The tasks to do now: late, due today, then in progress; the earliest
/// day first, then the most important.
#[must_use]
pub fn tasks(mut tasks: Vec<Task>, today: Day) -> Vec<Task> {
    let rank = |t: &Task| {
        if t.is_late(today) {
            Some(0)
        } else if t.due == Some(today) {
            Some(1)
        } else if t.status == nexora_tasks::Status::InProgress {
            Some(2)
        } else {
            None
        }
    };
    tasks.retain(|t| !t.is_done() && rank(t).is_some());
    tasks.sort_by_key(|t| {
        (
            rank(t),
            t.due.is_none(),
            t.due,
            std::cmp::Reverse(t.priority.level()),
        )
    });
    tasks.truncate(MAX_ROWS);
    tasks
}

/// Projects found by the searches since `since` (Unix milliseconds), last
/// first.
#[must_use]
pub fn found_since(projects: &[Project], since: i64) -> Vec<&Project> {
    let mut rows: Vec<&Project> = projects
        .iter()
        .filter(|p| shown(p) && p.source == Source::Discovered && p.created_at >= since)
        .collect();
    rows.sort_by_key(|p| std::cmp::Reverse(p.created_at));
    rows
}

#[cfg(test)]
pub(crate) mod tests {
    use nexora_projects::GitSummary;

    use super::*;

    pub(crate) fn project(name: &str) -> Project {
        Project {
            id: name.into(),
            name: name.into(),
            display_name: String::new(),
            path: String::new(),
            description: String::new(),
            primary_language: String::new(),
            language: String::new(),
            technologies: Vec::new(),
            tags: Vec::new(),
            source: Source::Discovered,
            status: Status::Active,
            favorite: false,
            is_git: false,
            volume_id: String::new(),
            created_at: 0,
            last_opened_at: 0,
            last_modified_at: 0,
            submodules: 0,
            editor: String::new(),
            color: String::new(),
            icon: String::new(),
            parent_id: String::new(),
            workspace: nexora_projects::Workspace::default(),
            git: None,
            remote: None,
        }
    }

    fn repo(name: &str, git: GitSummary) -> Project {
        Project {
            is_git: true,
            git: Some(git),
            ..project(name)
        }
    }

    fn names(rows: &[&Project]) -> Vec<String> {
        rows.iter().map(|p| p.name.clone()).collect()
    }

    #[test]
    fn recent_and_modified_projects_come_last_first() {
        let mut a = project("a");
        a.last_opened_at = 10;
        a.last_modified_at = 30;
        let mut b = project("b");
        b.last_opened_at = 20;
        let mut archived = project("archived");
        archived.status = Status::Archived;
        archived.last_opened_at = 99;
        let never = project("never");
        let all = [a, b, archived, never];
        assert_eq!(names(&recent(&all)), ["b", "a"]);
        assert_eq!(names(&modified(&all)), ["a"]);
    }

    #[test]
    fn favorites_are_sorted_by_name() {
        let mut z = project("Zeta");
        z.favorite = true;
        let mut a = project("alpha");
        a.favorite = true;
        let all = [z, a, project("other")];
        assert_eq!(names(&favorites(&all)), ["alpha", "Zeta"]);
    }

    #[test]
    fn the_most_urgent_repositories_come_first() {
        let clean = repo("clean", GitSummary::default());
        let behind = repo(
            "behind",
            GitSummary {
                has_ahead_behind: true,
                behind: 2,
                ..GitSummary::default()
            },
        );
        let changes = repo(
            "changes",
            GitSummary {
                untracked: 1,
                has_ahead_behind: true,
                ahead: 3,
                ..GitSummary::default()
            },
        );
        let conflicts = repo(
            "conflicts",
            GitSummary {
                conflicts: 1,
                unstaged: 4,
                ..GitSummary::default()
            },
        );
        let no_upstream = repo(
            "noUpstream",
            GitSummary {
                ahead: 5,
                ..GitSummary::default()
            },
        );
        let all = [clean, behind, changes, conflicts, no_upstream, project("folder")];
        let rows = attention(&all);
        let got: Vec<(&str, Attention)> = rows.iter().map(|(p, a)| (p.name.as_str(), *a)).collect();
        assert_eq!(
            got,
            [
                ("conflicts", Attention::Conflicts),
                ("changes", Attention::Changes),
                ("behind", Attention::Behind),
            ]
        );
    }

    #[test]
    fn activity_can_keep_only_the_commits_of_the_user() {
        let commit = |at, author: &str| GitSummary {
            last_commit_at: at,
            last_commit_author: author.into(),
            ..GitSummary::default()
        };
        let all = [
            repo("mine", commit(10, "Ada")),
            repo("theirs", commit(30, "Linus")),
            repo("mineToo", commit(20, "ada")),
            repo("empty", GitSummary::default()),
        ];
        assert_eq!(names(&activity(&all, None)), ["theirs", "mineToo", "mine"]);
        assert_eq!(names(&activity(&all, Some("Ada"))), ["mineToo", "mine"]);
        assert_eq!(activity(&all, Some("")).len(), 0);
    }

    #[test]
    fn only_discovered_projects_are_new() {
        let mut old = project("old");
        old.created_at = 5;
        let mut new = project("new");
        new.created_at = 50;
        let mut manual = project("manual");
        manual.created_at = 60;
        manual.source = Source::Manual;
        let all = [old, new, manual];
        assert_eq!(names(&found_since(&all, 10)), ["new"]);
    }

    #[test]
    fn late_tasks_come_before_those_of_today_and_in_progress() {
        let today = Day(100);
        let task = |id: &str, due: Option<i64>, status| Task {
            id: id.into(),
            due: due.map(Day),
            status,
            ..Task::default()
        };
        let rows = tasks(
            vec![
                task("doing", None, nexora_tasks::Status::InProgress),
                task("today", Some(100), nexora_tasks::Status::Todo),
                task("later", Some(101), nexora_tasks::Status::Todo),
                task("done", Some(90), nexora_tasks::Status::Done),
                task("late", Some(98), nexora_tasks::Status::Todo),
                task("later still", Some(95), nexora_tasks::Status::InProgress),
                task("some day", None, nexora_tasks::Status::Todo),
            ],
            today,
        );
        let ids: Vec<&str> = rows.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["later still", "late", "today", "doing"]);
    }
}
