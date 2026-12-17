//! Git configuration files and `HEAD`, read without running `git`.
//!
//! Used by project discovery, which must classify thousands of
//! repositories quickly; exact values (includes, global configuration) are
//! read later through the git command line.

use std::fmt;

/// Largest configuration file parsed. Real files are a few kilobytes;
/// anything bigger is not a Git configuration.
pub const MAX_SIZE: usize = 1 << 20;

/// One `key = value` line. `section` and `key` are lower case (Git compares
/// them without case); `subsection` keeps its case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Section.
    pub section: String,
    /// Subsection, empty when none.
    pub subsection: String,
    /// Key.
    pub key: String,
    /// Value.
    pub value: String,
}

/// A parsed configuration file, in file order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// The entries.
    pub entries: Vec<Entry>,
}

/// An invalid configuration file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    /// Line of the error (1-based; 0 for the whole file).
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid git configuration: line {}: {}",
            self.line, self.message
        )
    }
}

impl std::error::Error for SyntaxError {}

/// Parses the content of a Git configuration file.
///
/// # Errors
///
/// [`SyntaxError`] when the content is not a Git configuration.
pub fn parse(data: &[u8]) -> Result<Config, SyntaxError> {
    if data.len() > MAX_SIZE {
        return Err(SyntaxError {
            line: 0,
            message: "file too large".to_string(),
        });
    }
    let mut p = Parser {
        src: String::from_utf8_lossy(data).chars().collect(),
        pos: 0,
        line: 1,
        section: String::new(),
        subsection: String::new(),
        entries: Vec::new(),
    };
    p.parse()?;
    Ok(Config { entries: p.entries })
}

struct Parser {
    src: Vec<char>,
    pos: usize,
    line: usize,
    section: String,
    subsection: String,
    entries: Vec<Entry>,
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\x0c' | '\x0b')
}

fn is_key_char(c: char) -> bool {
    c == '-' || c.is_ascii_alphanumeric()
}

impl Parser {
    fn error(&self, message: impl Into<String>) -> SyntaxError {
        SyntaxError {
            line: self.line,
            message: message.into(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.src.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn skip_spaces(&mut self) {
        while self.peek().is_some_and(is_space) {
            self.pos += 1;
        }
    }

    fn skip_line(&mut self) {
        while let Some(c) = self.next() {
            if c == '\n' {
                break;
            }
        }
    }

    fn push(&mut self, key: String, value: String) {
        self.entries.push(Entry {
            section: self.section.clone(),
            subsection: self.subsection.clone(),
            key,
            value,
        });
    }

    fn parse(&mut self) -> Result<(), SyntaxError> {
        // A UTF-8 byte order mark is allowed at the start of the file.
        if self.peek() == Some('\u{feff}') {
            self.pos += 1;
        }
        loop {
            self.skip_spaces();
            match self.peek() {
                None => return Ok(()),
                Some('\n') => {
                    self.next();
                }
                Some('#' | ';') => self.skip_line(),
                Some('[') => {
                    self.next();
                    self.parse_section()?;
                }
                Some(c) if is_key_char(c) => {
                    if self.section.is_empty() {
                        return Err(self.error("key outside of a section"));
                    }
                    self.parse_entry()?;
                }
                Some(c) => return Err(self.error(format!("unexpected character {c:?}"))),
            }
        }
    }

    /// Reads `section]`, `section "sub"]` or the deprecated `section.sub]`
    /// form. The opening bracket is already read.
    fn parse_section(&mut self) -> Result<(), SyntaxError> {
        let mut name = String::new();
        loop {
            match self.next() {
                None | Some('\n') => return Err(self.error("unterminated section header")),
                Some(']') => {
                    let full = name.to_lowercase();
                    if full.is_empty() {
                        return Err(self.error("empty section name"));
                    }
                    // Deprecated [section.sub] form: the subsection is lower case.
                    let (section, sub) = full.split_once('.').unwrap_or((&full, ""));
                    self.section = section.to_string();
                    self.subsection = sub.to_string();
                    return Ok(());
                }
                Some(c) if is_space(c) => {
                    self.skip_spaces();
                    return self.parse_subsection(name.to_lowercase());
                }
                Some(c) if is_key_char(c) || c == '.' => name.push(c),
                Some(_) => return Err(self.error("invalid section name")),
            }
        }
    }

    fn parse_subsection(&mut self, section: String) -> Result<(), SyntaxError> {
        if section.is_empty() {
            return Err(self.error("empty section name"));
        }
        if self.next() != Some('"') {
            return Err(self.error("expected a quoted subsection"));
        }
        let mut sub = String::new();
        loop {
            match self.next() {
                None | Some('\n') => return Err(self.error("unterminated subsection")),
                Some('"') => break,
                Some('\\') => match self.next() {
                    None | Some('\n') => return Err(self.error("unterminated subsection")),
                    Some(c) => sub.push(c),
                },
                Some(c) => sub.push(c),
            }
        }
        if self.next() != Some(']') {
            return Err(self.error("expected ] after the subsection"));
        }
        self.section = section;
        self.subsection = sub;
        Ok(())
    }

    fn parse_entry(&mut self) -> Result<(), SyntaxError> {
        let mut key = String::new();
        while let Some(c) = self.peek().filter(|c| is_key_char(*c)) {
            key.push(c);
            self.pos += 1;
        }
        let key = key.to_lowercase();
        if !key.starts_with(|c: char| c.is_ascii_lowercase()) {
            return Err(self.error("key must start with a letter"));
        }
        self.skip_spaces();
        // A key without "=" is a boolean set to true.
        let value = match self.peek() {
            None | Some('\n') => "true".to_string(),
            Some('#' | ';') => {
                self.skip_line();
                "true".to_string()
            }
            Some('=') => {
                self.next();
                self.parse_value()?
            }
            Some(_) => return Err(self.error(format!("expected = after key {key:?}"))),
        };
        self.push(key, value);
        Ok(())
    }

    /// Reads a value up to the end of the line: quotes, escapes, line
    /// continuations and trailing comments.
    fn parse_value(&mut self) -> Result<String, SyntaxError> {
        let mut out = String::new();
        let mut quoted = false;
        // Whitespace kept only when followed by more content.
        let mut pending_space = 0;
        let mut started = false;
        loop {
            let c = match self.next() {
                None | Some('\n') if quoted => return Err(self.error("unterminated quoted value")),
                None | Some('\n') => return Ok(out),
                Some('#' | ';') if !quoted => {
                    self.skip_line();
                    return Ok(out);
                }
                Some(c) if is_space(c) && !quoted => {
                    if started {
                        pending_space += 1;
                    }
                    continue;
                }
                Some(c) => c,
            };
            if pending_space > 0 {
                out.push_str(&" ".repeat(pending_space));
                pending_space = 0;
            }
            match c {
                '"' => {
                    quoted = !quoted;
                    started = true;
                }
                '\\' => {
                    match self.next() {
                        None => return Err(self.error("unterminated escape")),
                        // Line continuation: the value goes on with the next line.
                        Some('\n') => {}
                        Some('\r') => {
                            if self.peek() == Some('\n') {
                                self.next();
                            }
                        }
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some('b') => {
                            out.pop();
                        }
                        Some(e @ ('"' | '\\')) => out.push(e),
                        Some(e) => return Err(self.error(format!("invalid escape \\{e}"))),
                    }
                    started = true;
                }
                c => {
                    out.push(c);
                    started = true;
                }
            }
        }
    }
}

/// A `[remote "name"]` section, with `url.<base>.insteadOf` and
/// `pushInsteadOf` already applied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Remote {
    /// Name.
    pub name: String,
    /// Fetch URLs.
    pub urls: Vec<String>,
    /// Empty when pushes go to `urls`.
    pub push_urls: Vec<String>,
    /// Refspecs.
    pub fetch: Vec<String>,
}

/// A `[branch "name"]` section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Branch {
    /// Name.
    pub name: String,
    /// Remote.
    pub remote: String,
    /// Merged ref.
    pub merge: String,
}

impl Config {
    /// The last value of `section.subsection.key`, if set. `section` and
    /// `key` ignore case.
    #[must_use]
    pub fn get(&self, section: &str, subsection: &str, key: &str) -> Option<&str> {
        let (section, key) = (section.to_lowercase(), key.to_lowercase());
        self.entries
            .iter()
            .rev()
            .find(|e| e.section == section && e.subsection == subsection && e.key == key)
            .map(|e| e.value.as_str())
    }

    /// Every value of `section.subsection.key`, in file order.
    #[must_use]
    pub fn get_all(&self, section: &str, subsection: &str, key: &str) -> Vec<String> {
        let (section, key) = (section.to_lowercase(), key.to_lowercase());
        self.entries
            .iter()
            .filter(|e| e.section == section && e.subsection == subsection && e.key == key)
            .map(|e| e.value.clone())
            .collect()
    }

    /// The subsections of `section`, in order of appearance.
    #[must_use]
    pub fn subsections(&self, section: &str) -> Vec<String> {
        let section = section.to_lowercase();
        let mut subs: Vec<String> = Vec::new();
        for e in self.entries.iter().filter(|e| e.section == section) {
            if !subs.contains(&e.subsection) {
                subs.push(e.subsection.clone());
            }
        }
        subs
    }

    /// Whether the file includes other files. Their values are not read
    /// here: callers needing exact values use the git command line.
    #[must_use]
    pub fn has_includes(&self) -> bool {
        self.entries
            .iter()
            .any(|e| (e.section == "include" || e.section == "includeif") && e.key == "path")
    }

    /// Whether `core.bare` is true.
    #[must_use]
    pub fn is_bare(&self) -> bool {
        self.get("core", "", "bare").is_some_and(parse_bool)
    }

    /// The remotes that have at least one URL.
    #[must_use]
    pub fn remotes(&self) -> Vec<Remote> {
        let mut remotes = Vec::new();
        for name in self.subsections("remote") {
            if name.is_empty() {
                continue;
            }
            let raw = self.get_all("remote", &name, "url");
            if raw.is_empty() {
                continue;
            }
            let urls = raw.iter().map(|u| self.rewrite(u, "insteadof")).collect();
            let mut push_urls: Vec<String> = self
                .get_all("remote", &name, "pushurl")
                .iter()
                .map(|u| self.rewrite(u, "insteadof"))
                .collect();
            if push_urls.is_empty() && self.has_rewrite("pushinsteadof") {
                push_urls = raw
                    .iter()
                    .filter_map(|u| {
                        let rewritten = self.rewrite(u, "pushinsteadof");
                        (rewritten != *u).then_some(rewritten)
                    })
                    .collect();
            }
            remotes.push(Remote {
                fetch: self.get_all("remote", &name, "fetch"),
                name,
                urls,
                push_urls,
            });
        }
        remotes
    }

    /// The `[branch "name"]` sections.
    #[must_use]
    pub fn branches(&self) -> Vec<Branch> {
        self.subsections("branch")
            .into_iter()
            .filter(|name| !name.is_empty())
            .map(|name| Branch {
                remote: self
                    .get("branch", &name, "remote")
                    .unwrap_or_default()
                    .to_string(),
                merge: self.get("branch", &name, "merge").unwrap_or_default().to_string(),
                name,
            })
            .collect()
    }

    fn has_rewrite(&self, key: &str) -> bool {
        self.entries.iter().any(|e| e.section == "url" && e.key == key)
    }

    /// Applies the longest matching `url.<base>.<key>` prefix, as Git does.
    fn rewrite(&self, url: &str, key: &str) -> String {
        let best = self
            .entries
            .iter()
            .filter(|e| {
                e.section == "url" && e.key == key && !e.value.is_empty() && url.starts_with(&e.value)
            })
            .max_by_key(|e| e.value.len());
        match best {
            Some(e) => format!("{}{}", e.subsection, &url[e.value.len()..]),
            None => url.to_string(),
        }
    }
}

/// A Git boolean (`true`, `yes`, `on`, `1`).
#[must_use]
pub fn parse_bool(value: &str) -> bool {
    matches!(value.trim().to_lowercase().as_str(), "true" | "yes" | "on" | "1")
}

/// The content of a `HEAD` file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// Short branch name, empty when detached.
    pub branch: String,
    /// Full symbolic ref (`refs/heads/main`), empty when detached.
    pub reference: String,
    /// Commit when detached.
    pub commit: String,
    /// Detached HEAD.
    pub detached: bool,
}

/// Parses `HEAD`: `ref: refs/heads/<branch>` or a commit (SHA-1 or
/// SHA-256). `None` for anything else.
#[must_use]
pub fn parse_head(data: &[u8]) -> Option<Head> {
    let text = String::from_utf8_lossy(data);
    let s = text.trim();
    if let Some(reference) = s.strip_prefix("ref:") {
        let reference = reference.trim();
        if reference.is_empty() || reference.contains([' ', '\t', '\n', '\0']) {
            return None;
        }
        // HEAD pointing outside refs/heads (rare) has no branch.
        let branch = reference.strip_prefix("refs/heads/").unwrap_or_default();
        return Some(Head {
            branch: branch.to_string(),
            reference: reference.to_string(),
            ..Head::default()
        });
    }
    is_object_id(s).then(|| Head {
        commit: s.to_lowercase(),
        detached: true,
        ..Head::default()
    })
}

/// Whether `s` is a full SHA-1 (40) or SHA-256 (64) object ID.
#[must_use]
pub fn is_object_id(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64) && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Parses a `.git` file (`gitdir: <path>`) of worktrees and submodules. The
/// path may be relative to the folder of the file.
#[must_use]
pub fn parse_git_file(data: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(data);
    let dir = text.trim().strip_prefix("gitdir:")?.trim();
    (!dir.is_empty() && !dir.contains(['\n', '\0'])).then(|| dir.to_string())
}
