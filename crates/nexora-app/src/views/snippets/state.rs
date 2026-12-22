//! What the snippets keep between sessions, in `snippets-view.json`: the
//! place shown and the order. A missing or damaged file gives the defaults.

use std::path::{Path, PathBuf};

use nexora_snippets::Snippet;

/// Which snippets are listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Place {
    #[default]
    All,
    Favorites,
    /// Those of a category.
    Category(String),
    /// Those of none.
    Unfiled,
}

impl Place {
    pub(crate) fn id(&self) -> String {
        match self {
            Self::All => "all".into(),
            Self::Favorites => "favorites".into(),
            Self::Category(id) => format!("category:{id}"),
            Self::Unfiled => "unfiled".into(),
        }
    }

    pub(crate) fn parse(id: &str) -> Self {
        match id {
            "favorites" => Self::Favorites,
            "unfiled" => Self::Unfiled,
            other => other
                .strip_prefix("category:")
                .map_or(Self::All, |id| Self::Category(id.to_string())),
        }
    }

    pub(crate) fn has(&self, snippet: &Snippet) -> bool {
        match self {
            Self::All => true,
            Self::Favorites => snippet.favorite,
            Self::Category(id) => snippet.category_id.as_ref() == Some(id),
            Self::Unfiled => snippet.category_id.is_none(),
        }
    }
}

/// The order of the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sort {
    /// Used or changed last.
    #[default]
    Recent,
    /// Copied most.
    Used,
    /// By title.
    Name,
}

impl Sort {
    pub(crate) const ALL: [Self; 3] = [Self::Recent, Self::Used, Self::Name];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Used => "used",
            Self::Name => "name",
        }
    }

    pub(crate) fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == code)
    }

    /// Orders snippets that are by title.
    pub(crate) fn apply<T: AsRef<Snippet>>(self, list: &mut [T]) {
        use std::cmp::Reverse;
        match self {
            Self::Recent => list.sort_by_key(|s| {
                let s = s.as_ref();
                Reverse(s.updated_at.max(s.used_at.unwrap_or(0)))
            }),
            Self::Used => list.sort_by_key(|s| Reverse(s.as_ref().uses)),
            Self::Name => {}
        }
    }
}

/// The state kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SnippetsState {
    pub(crate) place: Place,
    pub(crate) sort: Sort,
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Saved {
    place: String,
    sort: String,
}

impl SnippetsState {
    pub(crate) fn file(data: &Path) -> PathBuf {
        data.join("snippets-view.json")
    }

    pub(crate) fn load(path: &Path) -> Self {
        let saved: Saved = std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Self {
            place: Place::parse(&saved.place),
            sort: Sort::parse(&saved.sort).unwrap_or_default(),
        }
    }

    /// Writes the state atomically.
    pub(crate) fn save(&self, path: &Path) -> std::io::Result<()> {
        let data = serde_json::to_vec_pretty(&Saved {
            place: self.place.id(),
            sort: self.sort.as_str().into(),
        })?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    #[test]
    fn the_state_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = SnippetsState::file(dir.path());
        assert_eq!(SnippetsState::load(&file), SnippetsState::default());
        for place in [
            Place::Favorites,
            Place::Unfiled,
            Place::Category("a".into()),
            Place::All,
        ] {
            let state = SnippetsState {
                place,
                sort: Sort::Used,
            };
            state.save(&file).unwrap();
            assert_eq!(SnippetsState::load(&file), state);
        }
        std::fs::write(&file, "{").unwrap();
        assert_eq!(SnippetsState::load(&file), SnippetsState::default());
    }

    #[test]
    fn the_order_follows_the_use() {
        let snippet = |title: &str, uses, used_at, updated_at| {
            Rc::new(Snippet {
                title: title.into(),
                uses,
                used_at,
                updated_at,
                ..Snippet::default()
            })
        };
        let list = [
            snippet("a", 1, Some(5), 1),
            snippet("b", 9, Some(3), 2),
            snippet("c", 0, None, 4),
        ];
        let sorted = |sort: Sort| {
            let mut list = list.to_vec();
            sort.apply(&mut list);
            list.iter().map(|s| s.title.clone()).collect::<String>()
        };
        assert_eq!(sorted(Sort::Recent), "acb");
        assert_eq!(sorted(Sort::Used), "bac");
        assert_eq!(sorted(Sort::Name), "abc");
    }
}
