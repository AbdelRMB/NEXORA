//! The search engine of the palette: prefixes, ranking and "frecency"
//! (what is chosen often and lately comes first).
//!
//! Ranking, highest first:
//! - the title equals the query: 1.0; starts with it: 0.9; contains it as
//!   a word start: 0.8;
//! - otherwise the order of the matcher of the source (the same as its own
//!   list: Projects view, commands), spread from 0.7 down to 0.3;
//! - plus up to 0.25 for frecency and 0.1 for the project shown.
//!
//! Results are grouped by source; a group comes before another when its
//! best result scores more.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A source of results.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    /// Commands of the application (navigation, layout, terminals…).
    Command,
    /// Saved commands, run after the usual consent.
    Saved,
    /// Projects of the catalogue.
    Project,
    /// Snippets.
    Snippet,
    /// Tasks (full text index).
    Task,
    /// Notes (full text index).
    Note,
    /// Settings.
    Setting,
    /// Files of the project shown and of the favourites.
    File,
    /// Branches of the same projects.
    Branch,
    /// Commits.
    Commit,
    /// Issues and pull requests already read.
    GitHub,
    /// Development tools of this computer.
    Tool,
    /// Symbols of the file shown.
    Symbol,
    /// Symbols of the project, from its language servers.
    Name,
}

/// What the query is limited to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Every source.
    All,
    /// `>`: commands and saved commands.
    Commands,
    /// `p:`: projects.
    Projects,
    /// `s:`: snippets.
    Snippets,
    /// `t:`: tasks.
    Tasks,
    /// `n:`: notes.
    Notes,
    /// `f:`: files.
    Files,
    /// `c:`: commits.
    Commits,
    /// `b:`: branches.
    Branches,
    /// `@`: settings.
    Settings,
    /// `#`: symbols of the file shown, then of its project.
    Symbols,
}

impl Scope {
    /// Whether `source` is searched.
    #[must_use]
    pub fn includes(self, source: Source) -> bool {
        match self {
            // The symbols of a file would hide everything else.
            Scope::All => !matches!(source, Source::Symbol | Source::Name),
            Scope::Commands => matches!(source, Source::Command | Source::Saved),
            Scope::Projects => source == Source::Project,
            Scope::Snippets => source == Source::Snippet,
            Scope::Tasks => source == Source::Task,
            Scope::Notes => source == Source::Note,
            Scope::Files => source == Source::File,
            Scope::Commits => source == Source::Commit,
            Scope::Branches => source == Source::Branch,
            Scope::Settings => source == Source::Setting,
            Scope::Symbols => matches!(source, Source::Symbol | Source::Name),
        }
    }

    /// The prefix that selects it, empty for every source.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Scope::All => "",
            Scope::Commands => ">",
            Scope::Projects => "p:",
            Scope::Snippets => "s:",
            Scope::Tasks => "t:",
            Scope::Notes => "n:",
            Scope::Files => "f:",
            Scope::Commits => "c:",
            Scope::Branches => "b:",
            Scope::Settings => "@",
            Scope::Symbols => "#",
        }
    }
}

/// The scopes with a prefix.
const PREFIXED: [Scope; 10] = [
    Scope::Commands,
    Scope::Projects,
    Scope::Snippets,
    Scope::Tasks,
    Scope::Notes,
    Scope::Files,
    Scope::Commits,
    Scope::Branches,
    Scope::Settings,
    Scope::Symbols,
];

/// A query: its scope and the text searched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    /// The sources.
    pub scope: Scope,
    /// The text, prefix and surrounding spaces removed.
    pub text: String,
}

/// Reads the prefix of `input` (case ignored).
#[must_use]
pub fn parse(input: &str) -> Query {
    let trimmed = input.trim_start();
    let lower = trimmed.to_lowercase();
    let (scope, rest) = PREFIXED
        .into_iter()
        .find(|s| lower.starts_with(s.prefix()))
        .map_or((Scope::All, trimmed), |s| (s, &trimmed[s.prefix().len()..]));
    Query {
        scope,
        text: rest.trim().to_string(),
    }
}

/// The score of a match: how the title compares with the query, or else
/// its `position` among the `count` matches of its source.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "short lists")]
pub fn base_score(title: &str, query: &str, position: usize, count: usize) -> f64 {
    let (title, query) = (title.to_lowercase(), query.trim().to_lowercase());
    if query.is_empty() {
        return 0.5;
    }
    if title == query {
        1.0
    } else if title.starts_with(&query) {
        0.9
    } else if title
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(&query))
    {
        0.8
    } else {
        let rank = position as f64 / count.max(1) as f64;
        0.7 - 0.4 * rank
    }
}

/// The final score: `base` plus the frecency bonus, plus a bonus for the
/// project shown.
#[must_use]
pub fn final_score(base: f64, frecency: f64, shown: bool) -> f64 {
    base + (0.1 * (1.0 + frecency).ln()).min(0.25) + if shown { 0.1 } else { 0.0 }
}

/// The bonus of a project of the active workspace (none when every
/// project is in it).
#[must_use]
pub fn workspace_bonus<S: std::hash::BuildHasher>(
    members: Option<&std::collections::HashSet<String, S>>,
    id: &str,
) -> f64 {
    if members.is_some_and(|m| m.contains(id)) {
        0.15
    } else {
        0.0
    }
}

/// A result being ranked.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit<T> {
    /// Its source.
    pub source: Source,
    /// Its score.
    pub score: f64,
    /// What it is.
    pub item: T,
}

/// Groups the hits by source, each group sorted by score (stable), the
/// group of the best hit first.
#[must_use]
pub fn group<T>(hits: Vec<Hit<T>>) -> Vec<(Source, Vec<Hit<T>>)> {
    let mut groups: Vec<(Source, Vec<Hit<T>>)> = Vec::new();
    for hit in hits {
        match groups.iter_mut().find(|(s, _)| *s == hit.source) {
            Some((_, list)) => list.push(hit),
            None => groups.push((hit.source, vec![hit])),
        }
    }
    for (_, list) in &mut groups {
        list.sort_by(|a, b| b.score.total_cmp(&a.score));
    }
    let best = |list: &[Hit<T>]| list.first().map_or(f64::MIN, |h| h.score);
    groups.sort_by(|(sa, a), (sb, b)| best(b).total_cmp(&best(a)).then(sa.cmp(sb)));
    groups
}

/// Most entries kept by [`Frecency`].
pub const MAX_ENTRIES: usize = 300;

const DAY: i64 = 24 * 60 * 60 * 1000;

/// What was chosen in the palette: how often and when last (Unix
/// milliseconds), by key (`command:<id>`, `project:<id>`).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Frecency {
    entries: BTreeMap<String, (u32, i64)>,
    /// The texts searched, the last one first.
    #[serde(default)]
    searches: Vec<String>,
}

/// Searches kept.
pub const MAX_SEARCHES: usize = 100;

/// The file of the frecency, next to the layout of the window.
#[must_use]
pub fn file(data: &Path) -> PathBuf {
    data.join("palette.json")
}

impl Frecency {
    /// The frecency saved in `path`, empty when missing or unreadable.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    /// Writes it to `path`, replacing it at once.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(&tmp, path)
    }

    /// Notes that `key` was chosen at `now`; the oldest entries go past
    /// [`MAX_ENTRIES`].
    pub fn record(&mut self, key: &str, now: i64) {
        let entry = self.entries.entry(key.to_string()).or_insert((0, now));
        entry.0 = entry.0.saturating_add(1);
        entry.1 = now;
        while self.entries.len() > MAX_ENTRIES {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, at))| *at)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    /// Notes that `text` was searched, prefix included.
    pub fn searched(&mut self, text: &str) {
        let text = text.trim();
        self.searches.retain(|s| s != text);
        self.searches.insert(0, text.to_string());
        self.searches.truncate(MAX_SEARCHES);
    }

    /// Forgets the texts searched.
    pub fn forget_searches(&mut self) {
        self.searches.clear();
    }

    /// The texts searched, the last one first.
    #[must_use]
    pub fn searches(&self) -> &[String] {
        &self.searches
    }

    /// How often `key` was chosen, the recent choices counting more.
    #[must_use]
    pub fn score(&self, key: &str, now: i64) -> f64 {
        self.entries.get(key).map_or(0.0, |(count, at)| {
            let age = (now - at).max(0);
            let weight = if age < 4 * DAY {
                1.0
            } else if age < 14 * DAY {
                0.7
            } else if age < 31 * DAY {
                0.5
            } else if age < 90 * DAY {
                0.3
            } else {
                0.1
            };
            f64::from(*count) * weight
        })
    }

    /// The keys chosen, most frecent first.
    #[must_use]
    pub fn recent(&self, now: i64) -> Vec<&str> {
        let mut keys: Vec<(&str, f64, i64)> = self
            .entries
            .iter()
            .map(|(k, (_, at))| (k.as_str(), self.score(k, now), *at))
            .collect();
        keys.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
        keys.into_iter().map(|(k, _, _)| k).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_select_the_sources() {
        assert_eq!(
            parse("  notes "),
            Query {
                scope: Scope::All,
                text: "notes".into()
            }
        );
        assert_eq!(
            parse(">theme"),
            Query {
                scope: Scope::Commands,
                text: "theme".into()
            }
        );
        assert_eq!(
            parse("P: nexora"),
            Query {
                scope: Scope::Projects,
                text: "nexora".into()
            }
        );
        assert_eq!(
            parse("f:main.rs"),
            Query {
                scope: Scope::Files,
                text: "main.rs".into()
            }
        );
        assert_eq!(parse("C: fix").scope, Scope::Commits);
        assert_eq!(parse("b:").scope, Scope::Branches);
        assert_eq!(parse("s: undo").scope, Scope::Snippets);
        assert_eq!(parse("@font").scope, Scope::Settings);
        assert_eq!(parse("pnpm").scope, Scope::All);
        assert!(Scope::Commands.includes(Source::Saved));
        assert!(!Scope::Projects.includes(Source::Command));
        assert!(!Scope::Files.includes(Source::Project) && Scope::All.includes(Source::File));
        assert_eq!(parse("t: bug").scope, Scope::Tasks);
        assert!(Scope::Notes.includes(Source::Note) && !Scope::Notes.includes(Source::Task));
    }

    #[test]
    fn exact_and_prefix_matches_come_first() {
        let exact = base_score("Notes", "notes", 3, 4);
        let prefix = base_score("Notes app", "notes", 3, 4);
        let word = base_score("Open notes", "notes", 0, 4);
        let fuzzy_first = base_score("No tests", "notes", 0, 4);
        let fuzzy_last = base_score("Nothing else", "notes", 3, 4);
        assert!(exact > prefix && prefix > word && word > fuzzy_first && fuzzy_first > fuzzy_last);
        assert!(fuzzy_last >= 0.3);
    }

    #[test]
    fn frecency_and_the_shown_project_add_a_bounded_bonus() {
        let plain = final_score(0.5, 0.0, false);
        assert!((plain - 0.5).abs() < f64::EPSILON);
        assert!(final_score(0.5, 3.0, false) > plain);
        assert!(final_score(0.5, 1e9, false) <= 0.75 + f64::EPSILON);
        assert!(final_score(0.5, 0.0, true) > plain);
        // A frequent fuzzy match never passes an exact one.
        assert!(final_score(0.7, 1e9, false) < final_score(1.0, 0.0, false));
    }

    #[test]
    fn hits_are_grouped_best_group_first() {
        let hit = |source, score, item| Hit { source, score, item };
        let groups = group(vec![
            hit(Source::Command, 0.5, "a"),
            hit(Source::Project, 0.9, "p"),
            hit(Source::Command, 0.8, "b"),
            hit(Source::Project, 0.4, "q"),
        ]);
        let order: Vec<(Source, Vec<&str>)> = groups
            .iter()
            .map(|(s, l)| (*s, l.iter().map(|h| h.item).collect()))
            .collect();
        assert_eq!(
            order,
            [
                (Source::Project, vec!["p", "q"]),
                (Source::Command, vec!["b", "a"])
            ]
        );
    }

    #[test]
    fn frecency_prefers_frequent_and_recent_choices() {
        let now = 1_000 * DAY;
        let mut f = Frecency::default();
        f.record("command:old", now - 100 * DAY);
        f.record("command:old", now - 100 * DAY);
        f.record("command:old", now - 100 * DAY);
        f.record("project:a", now - DAY);
        f.record("project:a", now);
        f.record("command:once", now);
        assert_eq!(f.recent(now), ["project:a", "command:once", "command:old"]);
        assert!(f.score("missing", now).abs() < f64::EPSILON);
    }

    #[test]
    fn searches_are_kept_once_the_last_first() {
        let mut f = Frecency::default();
        for text in ["a", "f: b ", "a"] {
            f.searched(text);
        }
        assert_eq!(f.searches(), ["a", "f: b"]);
        for i in 0..MAX_SEARCHES + 5 {
            f.searched(&i.to_string());
        }
        assert_eq!(f.searches().len(), MAX_SEARCHES);
        f.forget_searches();
        assert_eq!(f.searches(), <[String; 0]>::default());
        // A file written before the searches were kept.
        let old: Frecency = serde_json::from_str(r#"{"entries":{"command:a":[1,2]}}"#).unwrap();
        assert!(old.searches().is_empty() && old.score("command:a", 2) > 0.0);
    }

    #[test]
    fn frecency_survives_a_restart_and_stays_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let path = file(dir.path());
        assert_eq!(Frecency::load(&path), Frecency::default());
        let mut f = Frecency::default();
        for i in 0..(MAX_ENTRIES + 20) {
            f.record(&format!("project:{i}"), i64::try_from(i).unwrap());
        }
        assert_eq!(f.entries.len(), MAX_ENTRIES);
        assert!(f.score("project:0", 0).abs() < f64::EPSILON);
        f.save(&path).unwrap();
        assert_eq!(Frecency::load(&path), f);
        std::fs::write(&path, b"[broken").unwrap();
        assert_eq!(Frecency::load(&path), Frecency::default());
    }
}
