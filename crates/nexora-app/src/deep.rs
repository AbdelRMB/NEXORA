//! The sources of the palette that read the disk or run git: the files, the
//! commits and the branches of a few projects (the one shown, then the
//! favourites). Searched in the background, after the others.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use nexora_core::CancelToken;
use nexora_git::LogOptions;
use nexora_projects::Project;

use crate::files::Files;
use crate::git::GitService;
use crate::search::{Query, Scope, Source};

/// Projects searched, at most.
const MAX_PLACES: usize = 8;
/// Results of a source asked by its prefix.
const MAX_ALONE: usize = 40;
/// Results of a source among all the others.
const MAX_AMONG: usize = 6;
/// Fewer characters are not searched among all the sources.
const MIN_AMONG: usize = 2;

/// A project searched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// Identifier of the project.
    pub id: String,
    /// Its name.
    pub title: String,
}

/// What a result is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A file, by its path in the project.
    File(String),
    /// A commit, by its hash.
    Commit(String),
    /// A branch, by its name.
    Branch(String),
    /// A pull request, by its number and its page.
    Pull(u64, String),
    /// An issue, by its number and its page.
    Issue(u64, String),
    /// A development tool, by its identifier.
    Tool(String),
    /// A symbol: its file, its line and its column (from 1).
    Name(String, usize, usize),
}

/// A result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Its project.
    pub place: Place,
    /// What it is.
    pub target: Target,
    /// The name of the file, the subject of the commit, the branch.
    pub title: String,
    /// The folder of the file, the author of the commit, the last commit of
    /// the branch.
    pub detail: String,
    /// When it changed last (Unix milliseconds); 0: no date.
    pub at: i64,
}

impl Found {
    /// The source it comes from.
    #[must_use]
    pub const fn source(&self) -> Source {
        match self.target {
            Target::File(_) => Source::File,
            Target::Commit(_) => Source::Commit,
            Target::Branch(_) => Source::Branch,
            Target::Pull(..) | Target::Issue(..) => Source::GitHub,
            Target::Tool(_) => Source::Tool,
            Target::Name(..) => Source::Name,
        }
    }
}

/// The projects to search: the one shown, then the favourites, the last
/// opened first.
#[must_use]
pub fn places(projects: &[Project], shown: &str) -> Vec<Place> {
    let mut chosen: Vec<&Project> = projects.iter().filter(|p| p.id == shown || p.favorite).collect();
    chosen.sort_by_key(|p| (p.id != shown, std::cmp::Reverse(p.last_opened_at)));
    chosen.truncate(MAX_PLACES);
    chosen
        .into_iter()
        .map(|p| Place {
            id: p.id.clone(),
            title: p.title().to_string(),
        })
        .collect()
}

/// Without a project shown: the favourites, then the last opened, then the
/// last modified. A project whose folder is gone is not searched.
#[must_use]
pub fn recent_places(projects: &[Project]) -> Vec<Place> {
    let mut chosen: Vec<&Project> = projects
        .iter()
        .filter(|p| p.status == nexora_projects::Status::Active)
        .collect();
    chosen.sort_by_key(|p| {
        (
            !p.favorite,
            std::cmp::Reverse(p.last_opened_at),
            std::cmp::Reverse(p.last_modified_at),
        )
    });
    chosen.truncate(MAX_PLACES);
    chosen
        .into_iter()
        .map(|p| Place {
            id: p.id.clone(),
            title: p.title().to_string(),
        })
        .collect()
}

/// The last commit of each project, as the catalogue keeps it: found without
/// running git.
#[must_use]
pub fn last_commits(projects: &[Project], text: &str, max: usize) -> Vec<Found> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let mut kept: Vec<(&Project, &nexora_projects::GitSummary)> = projects
        .iter()
        .filter_map(|p| p.git.as_ref().map(|git| (p, git)))
        .filter(|(_, git)| !git.last_commit_subject.is_empty())
        .filter(|(_, git)| {
            let text = format!("{} {}", git.last_commit_subject, git.last_commit_author).to_lowercase();
            words.iter().all(|w| text.contains(w.as_str()))
        })
        .collect();
    kept.sort_by_key(|(_, git)| std::cmp::Reverse(git.last_commit_at));
    kept.truncate(max);
    kept.into_iter()
        .map(|(p, git)| Found {
            place: Place {
                id: p.id.clone(),
                title: p.title().to_string(),
            },
            target: Target::Commit(String::new()),
            title: git.last_commit_subject.clone(),
            detail: git.last_commit_author.clone(),
            at: git.last_commit_at,
        })
        .collect()
}

/// The search. The names of the files are read once per project for as long
/// as it lives (the palette).
#[derive(Clone)]
pub struct Deep {
    files: Files,
    git: GitService,
    github: crate::github::GitHubService,
    environments: crate::environments::EnvService,
    subjects: Arc<std::sync::OnceLock<Vec<Found>>>,
    names: Arc<Mutex<HashMap<String, Arc<Vec<String>>>>>,
    extensions: crate::extensions::Extensions,
}

impl std::fmt::Debug for Deep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deep").finish_non_exhaustive()
    }
}

impl Deep {
    /// The search over the files, the repositories, and what is kept of
    /// GitHub and of the tools.
    #[must_use]
    pub fn of_services(services: &crate::startup::Services) -> Self {
        Self {
            files: services.files.clone(),
            git: services.git.clone(),
            github: services.github.clone(),
            environments: services.environments.clone(),
            extensions: services.extensions.clone(),
            subjects: Arc::default(),
            names: Arc::default(),
        }
    }

    /// Whether `query` needs this search.
    #[must_use]
    pub fn wanted(query: &Query) -> bool {
        match query.scope {
            Scope::Files | Scope::Commits | Scope::Branches => true,
            Scope::All => query.text.chars().count() >= MIN_AMONG,
            _ => false,
        }
    }

    /// The results of `query` in `places`, by source, the best first. A
    /// project that cannot be read has none. Blocks; empty once cancelled.
    #[must_use]
    pub fn search(&self, places: &[Place], query: &Query, cancel: &CancelToken) -> Vec<Found> {
        let max = if query.scope == Scope::All {
            MAX_AMONG
        } else {
            MAX_ALONE
        };
        // The history of the project shown only: the others give their last
        // commit (see `last_commits`).
        let shown = places.get(..1).unwrap_or_default();
        [
            (Source::File, places),
            (Source::Branch, places),
            (Source::Commit, shown),
            (Source::GitHub, places),
            (Source::Tool, places),
        ]
        .into_iter()
        .filter(|(source, _)| query.scope.includes(*source) && self.extensions.searches(*source))
        .flat_map(|(source, places)| self.of(source, places, &query.text, max, cancel))
        .collect()
    }

    /// The results of one source, at most `max`: none for a source that is
    /// not searched here. Blocks; empty once cancelled.
    #[must_use]
    pub fn of(
        &self,
        source: Source,
        places: &[Place],
        text: &str,
        max: usize,
        cancel: &CancelToken,
    ) -> Vec<Found> {
        let found = match source {
            Source::File => self.each(places, max, cancel, |p| self.files_of(p, text, max, cancel)),
            Source::Branch => self.each(places, max, cancel, |p| self.branches_of(p, text, max)),
            Source::Commit => self.each(places, max, cancel, |p| self.commits_of(p, text, max)),
            Source::GitHub => self.subjects_of(text, max),
            Source::Tool => self.tools_of(text, max),
            _ => Vec::new(),
        };
        if cancel.is_cancelled() {
            return Vec::new();
        }
        found
    }

    /// The issues and pull requests already read, with every word of `text`
    /// in their title, their repository or their number.
    fn subjects_of(&self, text: &str, max: usize) -> Vec<Found> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        self.subjects
            .get_or_init(|| {
                self.github.cached_subjects().unwrap_or_else(|e| {
                    tracing::debug!(error = %e, "GitHub is not searched");
                    Vec::new()
                })
            })
            .iter()
            .filter(|f| {
                let text = format!("{} {}", f.title, f.detail).to_lowercase();
                words.iter().all(|w| text.contains(w.as_str()))
            })
            .take(max)
            .cloned()
            .collect()
    }

    /// The installed tools named like `text`, as last detected.
    fn tools_of(&self, text: &str, max: usize) -> Vec<Found> {
        use nexora_environments::catalog;
        let text = text.trim().to_lowercase();
        let tools = self.environments.cached().ok().flatten().unwrap_or_default();
        tools
            .into_iter()
            .filter(|d| !d.installs.is_empty())
            .filter_map(|d| {
                let name = catalog::tool(&d.id)?.name;
                (name.to_lowercase().contains(&text) || d.id.contains(&text)).then(|| Found {
                    place: Place {
                        id: String::new(),
                        title: String::new(),
                    },
                    title: name.to_string(),
                    detail: d.version.unwrap_or_default(),
                    at: 0,
                    target: Target::Tool(d.id),
                })
            })
            .take(max)
            .collect()
    }

    #[allow(clippy::unused_self, reason = "reads as a step of the search")]
    fn each(
        &self,
        places: &[Place],
        max: usize,
        cancel: &CancelToken,
        read: impl Fn(&Place) -> Result<Vec<Found>, nexora_core::AppError>,
    ) -> Vec<Found> {
        let mut found = Vec::new();
        for place in places {
            if cancel.is_cancelled() || found.len() >= max {
                break;
            }
            match read(place) {
                Ok(list) => found.extend(list),
                Err(e) => tracing::debug!(error = %e, "a project is not searched"),
            }
        }
        found.truncate(max);
        found
    }

    fn files_of(
        &self,
        place: &Place,
        text: &str,
        max: usize,
        cancel: &CancelToken,
    ) -> Result<Vec<Found>, nexora_core::AppError> {
        let kept = self
            .names
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&place.id)
            .cloned();
        let names = if let Some(names) = kept {
            names
        } else {
            let names = Arc::new(self.files.names(&place.id, cancel)?);
            self.names
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(place.id.clone(), names.clone());
            names
        };
        let paths = if text.is_empty() {
            names.iter().take(max).cloned().collect()
        } else {
            crate::views::files::find(&names, text)
        };
        Ok(paths
            .into_iter()
            .take(max)
            .map(|path| {
                let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
                Found {
                    place: place.clone(),
                    title: name.to_string(),
                    detail: folder.to_string(),
                    at: 0,
                    target: Target::File(path.clone()),
                }
            })
            .collect())
    }

    fn branches_of(
        &self,
        place: &Place,
        text: &str,
        max: usize,
    ) -> Result<Vec<Found>, nexora_core::AppError> {
        let mut branches = self.git.branches(&place.id)?;
        // A remote branch followed by a local one is the same to the user.
        let followed: std::collections::HashSet<String> =
            branches.iter().map(|b| b.upstream.clone()).collect();
        branches.retain(|b| !(b.remote && followed.contains(&b.name)));
        let names: Vec<String> = branches.iter().map(|b| b.name.clone()).collect();
        Ok(crate::commands::rank(&names, text)
            .into_iter()
            .take(max)
            .map(|i| Found {
                place: place.clone(),
                target: Target::Branch(branches[i].name.clone()),
                title: branches[i].name.clone(),
                detail: branches[i].subject.clone(),
                at: branches[i].date * 1000,
            })
            .collect())
    }

    fn commits_of(&self, place: &Place, text: &str, max: usize) -> Result<Vec<Found>, nexora_core::AppError> {
        let options = LogOptions {
            all: true,
            search: text.to_string(),
            max,
            ..LogOptions::default()
        };
        Ok(self
            .git
            .log(&place.id, &options)?
            .into_iter()
            .map(|c| Found {
                place: place.clone(),
                title: c.subject,
                detail: format!("{} · {}", c.hash.get(..7).unwrap_or(&c.hash), c.author_name),
                at: c.author_time * 1000,
                target: Target::Commit(c.hash),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(id: &str, favorite: bool, opened: i64, commit: &str) -> Project {
        Project {
            favorite,
            last_opened_at: opened,
            git: Some(nexora_projects::GitSummary {
                last_commit_subject: commit.into(),
                last_commit_at: opened,
                ..Default::default()
            }),
            ..crate::views::dashboard::data::tests::project(id)
        }
    }

    #[test]
    fn the_shown_project_comes_before_the_favourites() {
        let projects = [
            project("a", true, 1, ""),
            project("b", false, 9, ""),
            project("c", true, 5, ""),
            project("d", false, 0, ""),
        ];
        let ids = |shown| -> Vec<String> { places(&projects, shown).into_iter().map(|p| p.id).collect() };
        assert_eq!(ids("d"), ["d", "c", "a"]);
        assert_eq!(ids(""), ["c", "a"]);
        let recent: Vec<String> = recent_places(&projects).into_iter().map(|p| p.id).collect();
        assert_eq!(recent, ["c", "a", "b", "d"]);
    }

    #[test]
    fn last_commits_are_found_by_words() {
        let projects = [
            project("a", false, 1, "Fix the export"),
            project("b", false, 2, "Export to CSV"),
            project("c", false, 3, ""),
        ];
        let found = |text| -> Vec<String> {
            last_commits(&projects, text, 10)
                .into_iter()
                .map(|f| f.place.id)
                .collect()
        };
        assert_eq!(found("export"), ["b", "a"]);
        assert_eq!(found("EXPORT fix"), ["a"]);
        assert_eq!(found(""), ["b", "a"]);
    }

    #[test]
    fn one_letter_does_not_read_every_repository() {
        assert!(!Deep::wanted(&crate::search::parse("a")));
        assert!(Deep::wanted(&crate::search::parse("ab")));
        assert!(Deep::wanted(&crate::search::parse("f:")));
        assert!(!Deep::wanted(&crate::search::parse("> theme")));
    }
}
