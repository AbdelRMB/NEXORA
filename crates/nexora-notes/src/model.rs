//! What a note is, and how it changes.

/// A tag, shared with the projects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    /// Identifier.
    pub id: String,
    /// Name.
    pub name: String,
    /// `#RRGGBB`, or empty.
    pub color: String,
}

/// A note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// Identifier.
    pub id: String,
    /// Its project; `None`: global.
    pub project_id: Option<String>,
    /// Its folder; `None`: at the root.
    pub folder_id: Option<String>,
    /// Title, on one line.
    pub title: String,
    /// Markdown. In a list: its start only.
    pub body: String,
    /// Grows with each change of the title or of the text.
    pub version: i64,
    /// Kept at hand.
    pub favorite: bool,
    /// First of the lists.
    pub pinned: bool,
    /// Its tags, by name.
    pub tags: Vec<Tag>,
    /// In the trash since (Unix milliseconds).
    pub deleted_at: Option<i64>,
    /// Unix milliseconds.
    pub created_at: i64,
    /// Last change of the title or of the text.
    pub updated_at: i64,
}

impl Note {
    /// The first words of the text, without the marks of Markdown.
    #[must_use]
    pub fn excerpt(&self) -> String {
        let mut out = String::new();
        for line in self.body.lines() {
            let line = line
                .trim()
                .trim_start_matches(['#', '>', '-', '*', '+', ' ', '`'])
                .trim();
            let line = line
                .strip_prefix("[ ] ")
                .or_else(|| line.strip_prefix("[x] "))
                .unwrap_or(line);
            if line.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push(' ');
            }
            out.extend(line.chars().filter(|c| !matches!(c, '*' | '`' | '[' | ']')));
            if out.chars().count() > 160 {
                break;
            }
        }
        out.chars().take(160).collect()
    }
}

/// A note to create.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewNote {
    /// Title.
    pub title: String,
    /// Markdown.
    pub body: String,
    /// Its project.
    pub project_id: Option<String>,
    /// Its folder.
    pub folder_id: Option<String>,
}

/// A change of how a note is filed. The text is written by
/// [`Repository::save`](crate::Repository::save).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Its folder.
    Folder(Option<String>),
    /// Its project.
    Project(Option<String>),
    /// Kept at hand.
    Favorite(bool),
    /// First of the lists.
    Pinned(bool),
    /// Its tags, by identifier.
    Tags(Vec<String>),
}

/// What a note is after it was saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
    /// To give to the next save.
    pub version: i64,
    /// Unix milliseconds.
    pub updated_at: i64,
}

/// An earlier text of a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    /// Identifier.
    pub id: String,
    /// Title it had.
    pub title: String,
    /// Text it had.
    pub body: String,
    /// When it was replaced (Unix milliseconds).
    pub at: i64,
}

/// A note that links to another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backlink {
    /// Identifier.
    pub id: String,
    /// Title.
    pub title: String,
}

/// Where a link leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// Title, as written.
    pub title: String,
    /// The note; `None`: no note has this title.
    pub note: Option<String>,
}
