//! A database, and what it holds.

use std::path::Path;

use nexora_core::{AppError, ErrorCode};

/// The kind of a database.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A SQLite file.
    Sqlite,
    /// PostgreSQL.
    Postgres,
    /// MySQL or MariaDB.
    MySql,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Self; 3] = [Self::Sqlite, Self::Postgres, Self::MySql];

    /// Its identifier, kept in the database.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
            Self::MySql => "mysql",
        }
    }

    /// The kind called `id`.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Its name, the same in every language.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sqlite => "SQLite",
            Self::Postgres => "PostgreSQL",
            Self::MySql => "MySQL / MariaDB",
        }
    }

    /// The port its servers listen to; zero: a file.
    #[must_use]
    pub const fn port(self) -> u16 {
        match self {
            Self::Sqlite => 0,
            Self::Postgres => 5432,
            Self::MySql => 3306,
        }
    }
}

/// How to reach a database, without its password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    /// The name the user gives it.
    pub name: String,
    /// Its kind.
    pub kind: Kind,
    /// Its server; empty for a file.
    pub host: String,
    /// Its port; zero for a file.
    pub port: u16,
    /// Its name on the server, or the path of its file.
    pub database: String,
    /// The user of the server.
    pub user: String,
    /// Speaks to the server encrypted, its certificate checked.
    pub tls: bool,
    /// Queries may change the data.
    pub writable: bool,
}

/// A database the user added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    /// Its id.
    pub id: String,
    /// How to reach it.
    pub draft: Draft,
}

fn wrong(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

impl Draft {
    /// The same, tidied.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`field`).
    pub fn checked(mut self) -> Result<Self, AppError> {
        for (field, text) in [
            ("name", &mut self.name),
            ("host", &mut self.host),
            ("database", &mut self.database),
            ("user", &mut self.user),
        ] {
            *text = text.trim().to_string();
            if text.chars().count() > 500 || text.chars().any(char::is_control) {
                return Err(wrong(field));
            }
        }
        if self.name.is_empty() {
            return Err(wrong("name"));
        }
        if self.kind == Kind::Sqlite {
            let path = Path::new(&self.database);
            if !path.is_absolute() || !path.is_file() {
                return Err(wrong("file"));
            }
            self.host.clear();
            self.user.clear();
            self.port = 0;
            self.tls = false;
            return Ok(self);
        }
        // A name or an address, never a path to a socket or a list.
        let host = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':');
        if self.host.is_empty() || !self.host.chars().all(host) {
            return Err(wrong("host"));
        }
        if self.port == 0 {
            return Err(wrong("port"));
        }
        if self.user.is_empty() {
            return Err(wrong("user"));
        }
        Ok(self)
    }
}

/// A column of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// Its name.
    pub name: String,
    /// Its type, in the words of the database.
    pub kind: String,
    /// Part of the primary key.
    pub key: bool,
}

/// A table or a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// Its schema (PostgreSQL) or database (MySQL); empty: the only one.
    pub schema: String,
    /// Its name.
    pub name: String,
    /// A view.
    pub view: bool,
    /// Its columns, in order.
    pub columns: Vec<Column>,
}

impl Table {
    /// The query that shows its first rows.
    #[must_use]
    pub fn select(&self, kind: Kind) -> String {
        let quote = if kind == Kind::MySql { '`' } else { '"' };
        let quoted = |name: &str| {
            let doubled = name.replace(quote, &format!("{quote}{quote}"));
            format!("{quote}{doubled}{quote}")
        };
        let schema = if self.schema.is_empty() {
            String::new()
        } else {
            format!("{}.", quoted(&self.schema))
        };
        format!("SELECT * FROM {schema}{} LIMIT 100", quoted(&self.name))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn draft(kind: Kind) -> Draft {
        Draft {
            name: " Shop ".into(),
            kind,
            host: "localhost".into(),
            port: kind.port(),
            database: "shop".into(),
            user: "me".into(),
            tls: false,
            writable: false,
        }
    }

    #[test]
    fn a_connection_is_checked_before_it_is_kept() {
        assert_eq!(draft(Kind::Postgres).checked().unwrap().name, "Shop");
        let refused = |change: fn(&mut Draft)| {
            let mut d = draft(Kind::MySql);
            change(&mut d);
            let e = d.checked().unwrap_err();
            assert_eq!(e.code(), ErrorCode::InvalidArgument);
            format!("{:?}", e.params())
        };
        assert!(refused(|d| d.name.clear()).contains("name"));
        assert!(refused(|d| d.host = "/var/run".into()).contains("host"));
        assert!(refused(|d| d.host = "a,b".into()).contains("host"));
        assert!(refused(|d| d.port = 0).contains("port"));
        assert!(refused(|d| d.user.clear()).contains("user"));
        assert!(refused(|d| d.database = "a\nb".into()).contains("database"));
        assert!(refused(|d| d.kind = Kind::Sqlite).contains("file"));
    }

    #[test]
    fn the_name_of_a_table_never_ends_the_query() {
        let mut table = Table {
            schema: String::new(),
            name: "a\"b`c".into(),
            view: false,
            columns: Vec::new(),
        };
        assert_eq!(table.select(Kind::Sqlite), "SELECT * FROM \"a\"\"b`c\" LIMIT 100");
        table.schema = "s".into();
        assert_eq!(table.select(Kind::MySql), "SELECT * FROM `s`.`a\"b``c` LIMIT 100");
    }
}
