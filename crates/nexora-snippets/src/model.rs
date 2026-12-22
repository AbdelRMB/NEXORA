//! What a snippet is.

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

/// A snippet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snippet {
    /// Identifier.
    pub id: String,
    /// Its project; `None`: global.
    pub project_id: Option<String>,
    /// Its category; `None`: none.
    pub category_id: Option<String>,
    /// Title, on one line.
    pub title: String,
    /// A code of [`LANGUAGES`](crate::LANGUAGES).
    pub language: String,
    /// What it is for.
    pub description: String,
    /// The code.
    pub code: String,
    /// Kept at hand.
    pub favorite: bool,
    /// How many times it was copied.
    pub uses: i64,
    /// The last time (Unix milliseconds).
    pub used_at: Option<i64>,
    /// Its tags, by name.
    pub tags: Vec<Tag>,
    /// Unix milliseconds.
    pub created_at: i64,
    /// Unix milliseconds.
    pub updated_at: i64,
}

impl Snippet {
    /// Whether every word of `words` (lower case) is in its title, its
    /// description, its tags, its language or its code.
    #[must_use]
    pub fn has(&self, words: &[String]) -> bool {
        if words.is_empty() {
            return true;
        }
        let mut text = format!("{}\n{}\n{}\n", self.title, self.description, self.language);
        for tag in &self.tags {
            text.push_str(&tag.name);
            text.push('\n');
        }
        let (text, mut code) = (text.to_lowercase(), None);
        words
            .iter()
            .all(|w| text.contains(w) || code.get_or_insert_with(|| self.code.to_lowercase()).contains(w))
    }
}

/// What one types of a snippet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    /// Title.
    pub title: String,
    /// Language; empty: guessed from the code.
    pub language: String,
    /// What it is for.
    pub description: String,
    /// The code.
    pub code: String,
    /// Its project.
    pub project_id: Option<String>,
    /// Its category.
    pub category_id: Option<String>,
    /// Its tags, by identifier.
    pub tags: Vec<String>,
}

/// A category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    /// Identifier.
    pub id: String,
    /// Name.
    pub name: String,
}
