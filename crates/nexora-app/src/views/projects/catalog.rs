//! The project list engine: fuzzy search, combinable filters, sorts and
//! groups, run on the whole catalogue in memory (a few thousand projects at
//! most), as the Go version does in the page.

use std::cmp::Ordering;

use nexora_projects::{Project, Status};
use nexora_widgets::data::natural_cmp;

/// The statuses a view shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusView {
    /// Active, missing and on an absent drive: archived and hidden ones
    /// are left out.
    #[default]
    Default,
    /// Archived.
    Archived,
    /// Hidden.
    Hidden,
    /// Missing, or on an absent drive.
    Missing,
}

impl StatusView {
    /// Every view, in menu order.
    pub const ALL: [StatusView; 4] = [
        StatusView::Default,
        StatusView::Missing,
        StatusView::Archived,
        StatusView::Hidden,
    ];

    /// The stable text (translation keys).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            StatusView::Default => "default",
            StatusView::Archived => "archived",
            StatusView::Hidden => "hidden",
            StatusView::Missing => "missing",
        }
    }

    fn shows(self, status: Status) -> bool {
        match self {
            StatusView::Default => matches!(
                status,
                Status::Active | Status::Missing | Status::VolumeUnavailable
            ),
            StatusView::Archived => status == Status::Archived,
            StatusView::Hidden => status == Status::Hidden,
            StatusView::Missing => matches!(status, Status::Missing | Status::VolumeUnavailable),
        }
    }
}

/// A Git state, the most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitFilter {
    /// Unmerged files.
    Conflicts,
    /// Changes in the working tree or the index.
    Modified,
    /// Commits to push.
    Ahead,
    /// Commits to pull.
    Behind,
    /// Nothing to do.
    Clean,
}

impl GitFilter {
    /// Every state, in menu order.
    pub const ALL: [GitFilter; 5] = [
        GitFilter::Modified,
        GitFilter::Ahead,
        GitFilter::Behind,
        GitFilter::Conflicts,
        GitFilter::Clean,
    ];

    /// The stable text (translation keys).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            GitFilter::Conflicts => "conflicts",
            GitFilter::Modified => "modified",
            GitFilter::Ahead => "ahead",
            GitFilter::Behind => "behind",
            GitFilter::Clean => "clean",
        }
    }
}

/// How the list is sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    /// By name.
    #[default]
    Name,
    /// Last opened.
    Opened,
    /// Last modified.
    Modified,
    /// Added to the catalogue.
    Discovered,
    /// Main language.
    Language,
    /// Git state.
    Git,
}

impl SortKey {
    /// Every key, in menu order.
    pub const ALL: [SortKey; 6] = [
        SortKey::Name,
        SortKey::Opened,
        SortKey::Modified,
        SortKey::Discovered,
        SortKey::Language,
        SortKey::Git,
    ];

    /// The stable text (translation keys).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Opened => "opened",
            SortKey::Modified => "modified",
            SortKey::Discovered => "discovered",
            SortKey::Language => "language",
            SortKey::Git => "git",
        }
    }
}

/// How rows are grouped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupKey {
    /// No groups.
    #[default]
    None,
    /// Main language.
    Language,
    /// First tag.
    Tag,
    /// Drive.
    Volume,
    /// Parent folder.
    Parent,
    /// GitHub owner.
    Owner,
    /// Status.
    Status,
}

impl GroupKey {
    /// Every key, in menu order.
    pub const ALL: [GroupKey; 7] = [
        GroupKey::None,
        GroupKey::Language,
        GroupKey::Tag,
        GroupKey::Volume,
        GroupKey::Parent,
        GroupKey::Owner,
        GroupKey::Status,
    ];

    /// The stable text (translation keys).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            GroupKey::None => "none",
            GroupKey::Language => "language",
            GroupKey::Tag => "tag",
            GroupKey::Volume => "volume",
            GroupKey::Parent => "parent",
            GroupKey::Owner => "owner",
            GroupKey::Status => "status",
        }
    }
}

/// Whether the repository is on GitHub.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitHubFilter {
    /// Either.
    #[default]
    Any,
    /// On GitHub.
    Yes,
    /// Elsewhere, or no remote.
    No,
}

/// The filters of the list.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Criteria {
    /// Fuzzy text.
    pub text: String,
    /// Statuses shown.
    pub view: StatusView,
    /// Favorites only.
    pub favorites: bool,
    /// Opened in the last [`RECENT_DAYS`] days.
    pub recent: bool,
    /// Tag ids: any of them.
    pub tags: Vec<String>,
    /// Languages: any of them.
    pub languages: Vec<String>,
    /// Technologies: any of them.
    pub technologies: Vec<String>,
    /// Volume ids: any of them.
    pub volumes: Vec<String>,
    /// On GitHub or not.
    pub github: GitHubFilter,
    /// Git states: any of them.
    pub git: Vec<GitFilter>,
}

impl Criteria {
    /// Number of filters set (besides the text and the view).
    #[must_use]
    pub fn active_filters(&self) -> usize {
        usize::from(self.favorites)
            + usize::from(self.recent)
            + self.tags.len()
            + self.languages.len()
            + self.technologies.len()
            + self.volumes.len()
            + usize::from(self.github != GitHubFilter::Any)
            + self.git.len()
    }

    /// Whether the text or a filter narrows the list.
    #[must_use]
    pub fn is_filtering(&self) -> bool {
        !self.text.trim().is_empty() || self.active_filters() > 0
    }
}

/// The order of the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Sort {
    /// Key.
    pub key: SortKey,
    /// Largest first.
    pub descending: bool,
}

/// "Recently opened" covers this many days.
pub const RECENT_DAYS: i64 = 7;

/// A fuzzy match: its score and the positions (in characters) of the
/// matched characters, for highlighting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FuzzyMatch {
    /// Higher is better.
    pub score: i64,
    /// Matched character positions.
    pub indices: Vec<usize>,
}

fn is_separator(c: char) -> bool {
    matches!(c, ' ' | '-' | '_' | '.' | '/' | '\\' | ':')
}

fn lower_chars(s: &str) -> Vec<char> {
    s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

fn find(haystack: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from);
    }
    (from..=haystack.len().checked_sub(needle.len())?).find(|&i| haystack[i..i + needle.len()] == *needle)
}

/// Matches the characters of `query` in order inside `text` (case
/// ignored). A plain substring is best; then consecutive characters, word
/// starts and an early first match score more. `None` when a character is
/// missing.
#[must_use]
#[allow(clippy::cast_possible_wrap, reason = "short texts")]
pub fn fuzzy_match(query: &str, text: &str) -> Option<FuzzyMatch> {
    let q = lower_chars(query.trim());
    if q.is_empty() {
        return Some(FuzzyMatch::default());
    }
    let t = lower_chars(text);
    if let Some(at) = find(&t, &q, 0) {
        let word_start = at == 0 || is_separator(t[at - 1]);
        return Some(FuzzyMatch {
            score: 1000 + q.len() as i64 * 10 + if word_start { 50 } else { 0 } - at as i64,
            indices: (at..at + q.len()).collect(),
        });
    }
    let mut indices: Vec<usize> = Vec::new();
    let mut score = 0i64;
    let mut from = 0;
    for &c in q.iter().filter(|c| **c != ' ') {
        let i = (from..t.len()).find(|&i| t[i] == c)?;
        if indices.last().is_some_and(|&p| i == p + 1) {
            score += 15;
        }
        if i == 0 || is_separator(t[i - 1]) {
            score += 10;
        }
        score -= (i - from).min(10) as i64;
        indices.push(i);
        from = i + 1;
    }
    Some(FuzzyMatch { score, indices })
}

/// Where the text query was found in a project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectMatch {
    /// Higher is better.
    pub score: i64,
    /// Matched positions in the title.
    pub title: Vec<usize>,
    /// Matched positions in the path.
    pub path: Vec<usize>,
}

/// Searches the name, the path, the tags and the description. The name
/// counts most; a match spread over a long path counts little.
#[must_use]
pub fn match_project(p: &Project, query: &str) -> Option<ProjectMatch> {
    if query.trim().is_empty() {
        return Some(ProjectMatch::default());
    }
    let title = fuzzy_match(query, p.title());
    let path = fuzzy_match(query, &p.path).filter(|m| m.score > 0);
    let tag = p
        .tags
        .iter()
        .filter_map(|t| fuzzy_match(query, &t.name))
        .max_by_key(|m| m.score);
    let description = (!p.description.is_empty())
        .then(|| fuzzy_match(query, &p.description))
        .flatten()
        .filter(|m| m.score > 0);
    let score = [
        title.as_ref().map(|m| m.score + 200),
        tag.map(|m| m.score + 100),
        path.as_ref().map(|m| m.score),
        description.map(|m| m.score - 100),
    ]
    .into_iter()
    .flatten()
    .max()?;
    Some(ProjectMatch {
        score,
        title: title.map_or_else(Vec::new, |m| m.indices),
        path: path.map_or_else(Vec::new, |m| m.indices),
    })
}

/// The Git state of a project, the most urgent first; `None` when unknown.
#[must_use]
pub fn git_state(p: &Project) -> Option<GitFilter> {
    let g = p
        .git
        .as_ref()
        .filter(|g| g.checked_at != 0 && g.error_code.is_empty())?;
    Some(if g.conflicts > 0 {
        GitFilter::Conflicts
    } else if g.staged + g.unstaged + g.untracked > 0 {
        GitFilter::Modified
    } else if g.ahead > 0 {
        GitFilter::Ahead
    } else if g.behind > 0 {
        GitFilter::Behind
    } else {
        GitFilter::Clean
    })
}

fn git_matches(p: &Project, wanted: &[GitFilter]) -> bool {
    let Some(g) = p
        .git
        .as_ref()
        .filter(|g| g.checked_at != 0 && g.error_code.is_empty())
    else {
        return false;
    };
    wanted.iter().any(|w| match w {
        GitFilter::Conflicts => g.conflicts > 0,
        GitFilter::Modified => g.staged + g.unstaged + g.untracked > 0,
        GitFilter::Ahead => g.ahead > 0,
        GitFilter::Behind => g.behind > 0,
        GitFilter::Clean => git_state(p) == Some(GitFilter::Clean),
    })
}

/// A shown project and where the text matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Index of the project in the catalogue.
    pub index: usize,
    /// The match.
    pub matched: ProjectMatch,
}

/// The rows of `projects` that pass the criteria; `now` (Unix
/// milliseconds) is used for "recently opened".
#[must_use]
pub fn filter_projects(projects: &[Project], c: &Criteria, now: i64) -> Vec<Row> {
    let recent_since = now - RECENT_DAYS * 24 * 3600 * 1000;
    projects
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            c.view.shows(p.status)
                && (!c.favorites || p.favorite)
                && (!c.recent || p.last_opened_at >= recent_since)
                && (c.tags.is_empty() || p.tags.iter().any(|t| c.tags.contains(&t.id)))
                && (c.languages.is_empty() || c.languages.contains(&p.language))
                && (c.technologies.is_empty() || p.technologies.iter().any(|t| c.technologies.contains(t)))
                && (c.volumes.is_empty() || c.volumes.contains(&p.volume_id))
                && (c.github == GitHubFilter::Any
                    || p.remote.as_ref().is_some_and(nexora_projects::Remote::is_github)
                        == (c.github == GitHubFilter::Yes))
                && (c.git.is_empty() || git_matches(p, &c.git))
        })
        .filter_map(|(index, p)| match_project(p, &c.text).map(|matched| Row { index, matched }))
        .collect()
}

/// Sorts the rows. With a text query, the best matches come first; then
/// favorites, then the chosen order, then the name.
pub fn sort_rows(rows: &mut [Row], projects: &[Project], sort: Sort, searching: bool) {
    let by_key = |a: &Project, b: &Project| -> Ordering {
        match sort.key {
            SortKey::Opened => a.last_opened_at.cmp(&b.last_opened_at),
            SortKey::Modified => a.last_modified_at.cmp(&b.last_modified_at),
            SortKey::Discovered => a.created_at.cmp(&b.created_at),
            SortKey::Language => {
                let language = |p: &Project| {
                    if p.language.is_empty() {
                        "~".to_string()
                    } else {
                        p.language.clone()
                    }
                };
                natural_cmp(&language(a), &language(b))
            }
            SortKey::Git => {
                let rank = |p: &Project| git_state(p).map_or(9, |s| s as u8);
                rank(a).cmp(&rank(b))
            }
            SortKey::Name => natural_cmp(a.title(), b.title()),
        }
    };
    rows.sort_by(|ra, rb| {
        let (a, b) = (&projects[ra.index], &projects[rb.index]);
        let relevance = if searching {
            rb.matched.score.cmp(&ra.matched.score)
        } else {
            Ordering::Equal
        };
        let keyed = if sort.descending {
            by_key(b, a)
        } else {
            by_key(a, b)
        };
        relevance
            .then_with(|| b.favorite.cmp(&a.favorite))
            .then(keyed)
            .then_with(|| natural_cmp(a.title(), b.title()))
    });
}

/// The group of a project; special keys start with `~` and are translated
/// by the view (`~none`, `~status:<status>`).
#[must_use]
pub fn group_of(p: &Project, group: GroupKey) -> String {
    let or_none = |s: &str| {
        if s.is_empty() {
            "~none".to_string()
        } else {
            s.to_string()
        }
    };
    match group {
        GroupKey::None => String::new(),
        GroupKey::Language => or_none(&p.language),
        GroupKey::Tag => p
            .tags
            .first()
            .map_or_else(|| "~none".to_string(), |t| t.name.clone()),
        GroupKey::Volume => or_none(&p.volume_id),
        GroupKey::Parent => match p.path.rfind(['\\', '/']) {
            Some(cut) if cut > 0 => p.path[..cut].to_string(),
            _ => p.path.clone(),
        },
        GroupKey::Owner => or_none(p.remote.as_ref().map_or("", |r| r.owner.as_str())),
        GroupKey::Status => format!("~status:{}", p.status.as_str()),
    }
}

/// Shortens a path for a narrow column: the drive or root, an ellipsis,
/// then the last two folders (`D:\…\work\app`). Short paths stay whole.
#[must_use]
pub fn short_path(path: &str) -> String {
    const KEEP: usize = 2;
    let separator = if path.contains('\\') { "\\" } else { "/" };
    let parts: Vec<&str> = path
        .split(['\\', '/'])
        .enumerate()
        .filter(|(i, part)| !part.is_empty() || *i == 0)
        .map(|(_, part)| part)
        .collect();
    if parts.len() <= KEEP + 2 {
        return path.to_string();
    }
    let mut out = vec![parts[0], "…"];
    out.extend(&parts[parts.len() - KEEP..]);
    out.join(separator)
}

#[cfg(test)]
mod tests {
    use nexora_projects::{GitSummary, Remote, Source, Tag, Workspace};

    use super::*;

    fn project(name: &str) -> Project {
        Project {
            id: name.to_string(),
            name: name.to_string(),
            display_name: String::new(),
            path: format!(r"C:\code\{name}"),
            description: String::new(),
            primary_language: String::new(),
            language: String::new(),
            technologies: Vec::new(),
            tags: Vec::new(),
            source: Source::Discovered,
            status: Status::Active,
            favorite: false,
            is_git: true,
            volume_id: String::new(),
            created_at: 0,
            last_opened_at: 0,
            last_modified_at: 0,
            submodules: 0,
            notes: String::new(),
            editor: String::new(),
            color: String::new(),
            icon: String::new(),
            parent_id: String::new(),
            workspace: Workspace::default(),
            git: None,
            remote: None,
        }
    }

    fn names(rows: &[Row], projects: &[Project]) -> Vec<String> {
        rows.iter().map(|r| projects[r.index].name.clone()).collect()
    }

    #[test]
    fn fuzzy_search_prefers_substrings_and_word_starts() {
        let m = fuzzy_match("api", "my-api-server").unwrap();
        assert_eq!(m.indices, [3, 4, 5]);
        assert!(m.score > fuzzy_match("api", "rapid").unwrap().score);
        let spread = fuzzy_match("mas", "my-api-server").unwrap();
        assert_eq!(spread.indices, [0, 3, 7]);
        assert!(fuzzy_match("xyz", "my-api").is_none());
        assert_eq!(fuzzy_match("  ", "x").unwrap().score, 0);
    }

    #[test]
    fn filters_combine_and_the_default_view_hides_archived_projects() {
        let mut a = project("alpha");
        a.favorite = true;
        a.language = "go".into();
        a.remote = Some(Remote {
            provider: "github".into(),
            host: "github.com".into(),
            owner: "me".into(),
            repo: "alpha".into(),
            clones: 1,
        });
        let mut b = project("beta");
        b.status = Status::Archived;
        let mut c = project("gamma");
        c.language = "rust".into();
        c.last_opened_at = 10 * 24 * 3600 * 1000;
        c.tags = vec![Tag {
            id: "t1".into(),
            name: "work".into(),
            color: String::new(),
        }];
        c.git = Some(GitSummary {
            checked_at: 1,
            unstaged: 2,
            ..GitSummary::default()
        });
        let projects = vec![a, b, c];
        let now = 11 * 24 * 3600 * 1000;
        let all = |c: &Criteria| names(&filter_projects(&projects, c, now), &projects);
        assert_eq!(all(&Criteria::default()), ["alpha", "gamma"]);
        let archived = Criteria {
            view: StatusView::Archived,
            ..Criteria::default()
        };
        assert_eq!(all(&archived), ["beta"]);
        let github = Criteria {
            github: GitHubFilter::Yes,
            ..Criteria::default()
        };
        assert_eq!(all(&github), ["alpha"]);
        let combined = Criteria {
            recent: true,
            tags: vec!["t1".into()],
            git: vec![GitFilter::Modified],
            languages: vec!["rust".into()],
            ..Criteria::default()
        };
        assert_eq!(all(&combined), ["gamma"]);
        assert_eq!(combined.active_filters(), 4);
        let text = Criteria {
            text: "work".into(),
            ..Criteria::default()
        };
        assert_eq!(all(&text), ["gamma"]);
        assert_eq!(git_state(&projects[2]), Some(GitFilter::Modified));
    }

    #[test]
    fn sorting_puts_matches_then_favorites_first() {
        let mut projects = vec![project("app10"), project("app9"), project("zeta")];
        projects[2].favorite = true;
        let mut rows = filter_projects(&projects, &Criteria::default(), 0);
        sort_rows(&mut rows, &projects, Sort::default(), false);
        assert_eq!(names(&rows, &projects), ["zeta", "app9", "app10"]);
        sort_rows(
            &mut rows,
            &projects,
            Sort {
                key: SortKey::Name,
                descending: true,
            },
            false,
        );
        assert_eq!(names(&rows, &projects), ["zeta", "app10", "app9"]);
        let search = Criteria {
            text: "app9".into(),
            ..Criteria::default()
        };
        let mut found = filter_projects(&projects, &search, 0);
        sort_rows(&mut found, &projects, Sort::default(), true);
        assert_eq!(names(&found, &projects)[0], "app9");
    }

    #[test]
    fn long_paths_are_shortened() {
        assert_eq!(short_path(r"D:\code\work\team\app"), r"D:\…\team\app");
        assert_eq!(short_path(r"D:\code\app"), r"D:\code\app");
        assert_eq!(short_path("/home/me/src/team/app"), "/…/team/app");
    }

    #[test]
    fn groups_use_special_keys() {
        let mut p = project("alpha");
        assert_eq!(group_of(&p, GroupKey::Language), "~none");
        assert_eq!(group_of(&p, GroupKey::Parent), r"C:\code");
        assert_eq!(group_of(&p, GroupKey::Status), "~status:active");
        p.language = "go".into();
        assert_eq!(group_of(&p, GroupKey::Language), "go");
    }
}
