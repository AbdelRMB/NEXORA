//! Keyboard shortcuts: scopes, chords, conflicts, keys reserved in the
//! terminal, physical letter and digit keys.
//!
//! Keys are written like `Mod+Shift+K`; a chord is several combinations
//! separated by spaces (`Mod+K Mod+S`). `Mod` is Ctrl on Windows and Linux,
//! Cmd on macOS. The registry only decides: it returns the identifier of the
//! shortcut to run.

use std::time::{Duration, Instant};

/// Scopes, from the most general to the most specific. `Terminal` captures
/// every key except the reserved global shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    /// Everywhere.
    Global,
    /// The current view.
    View,
    /// An open dialog (alone: the rest of the window is inert).
    Dialog,
    /// The terminal has the focus.
    Terminal,
}

/// Global shortcuts that keep working inside the terminal.
pub const RESERVED_IN_TERMINAL: [&str; 4] = [
    "palette.open",
    "shortcuts.help",
    "layout.toggleBottomPanel",
    "terminal.newTab",
];

/// How long a chord waits for its next key.
pub const CHORD_TIMEOUT: Duration = Duration::from_millis(1500);

const MODIFIERS: [&str; 4] = ["ctrl", "alt", "shift", "meta"];

/// An invalid key text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidKeys(pub String);

impl std::fmt::Display for InvalidKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "shortcut {:?} has no key", self.0)
    }
}

impl std::error::Error for InvalidKeys {}

fn alias(key: &str) -> &str {
    match key {
        "esc" => "escape",
        "return" => "enter",
        " " => "space",
        "plus" => "+",
        "arrowup" => "up",
        "arrowdown" => "down",
        "arrowleft" => "left",
        "arrowright" => "right",
        "del" => "delete",
        other => other,
    }
}

/// Normalises one combination: `Shift+Mod+k` → `ctrl+shift+k`.
///
/// # Errors
///
/// [`InvalidKeys`] for a combination without key.
pub fn normalize_combo(combo: &str, mac: bool) -> Result<String, InvalidKeys> {
    let mut mods = [false; 4];
    let mut key = String::new();
    for part in combo
        .split('+')
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
    {
        let part = match part.as_str() {
            "mod" if mac => "meta".to_string(),
            "mod" => "ctrl".to_string(),
            "cmd" => "meta".to_string(),
            _ => part,
        };
        match MODIFIERS.iter().position(|m| *m == part) {
            Some(i) => mods[i] = true,
            None => key = alias(&part).to_string(),
        }
    }
    // "Mod++" : the last part is the "+" key.
    if key.is_empty() && combo.ends_with("++") {
        key = "+".into();
    }
    if key.is_empty() {
        return Err(InvalidKeys(combo.to_string()));
    }
    let mut out: Vec<&str> = MODIFIERS
        .iter()
        .zip(mods)
        .filter(|(_, on)| *on)
        .map(|(m, _)| *m)
        .collect();
    out.push(&key);
    Ok(out.join("+"))
}

/// Normalises a whole sequence: `Mod+K Mod+S` → `["ctrl+k", "ctrl+s"]`.
///
/// # Errors
///
/// [`InvalidKeys`] if one combination has no key.
pub fn parse_sequence(sequence: &str, mac: bool) -> Result<Vec<String>, InvalidKeys> {
    sequence
        .split_whitespace()
        .map(|c| normalize_combo(c, mac))
        .collect()
}

/// Key names of a sequence, for display: `[["ctrl", "k"], ["ctrl", "s"]]`.
///
/// # Errors
///
/// [`InvalidKeys`].
pub fn display_sequence(sequence: &str, mac: bool) -> Result<Vec<Vec<String>>, InvalidKeys> {
    Ok(parse_sequence(sequence, mac)?
        .iter()
        .map(|c| {
            // `ctrl++`: the last key is `+` itself.
            let (held, plus) = c.strip_suffix('+').map_or((c.as_str(), None), |h| (h, Some("+")));
            held.split('+')
                .filter(|k| !k.is_empty())
                .chain(plus)
                .map(String::from)
                .collect()
        })
        .collect())
}

/// A key press, with letters and digits at their physical (US) position.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one flag per modifier key, like keyboard events"
)]
pub struct KeyPress {
    /// Key name, lower case (`k`, `1`, `escape`, `?`…).
    pub key: String,
    /// Ctrl held.
    pub ctrl: bool,
    /// Alt held.
    pub alt: bool,
    /// Shift held.
    pub shift: bool,
    /// Windows or Cmd key held.
    pub meta: bool,
}

impl KeyPress {
    /// A press of `key` with `mods` (`ctrl`, `alt`, `shift`, `meta`).
    #[must_use]
    pub fn new(key: &str, mods: &[&str]) -> Self {
        Self {
            key: key.to_lowercase(),
            ctrl: mods.contains(&"ctrl"),
            alt: mods.contains(&"alt"),
            shift: mods.contains(&"shift"),
            meta: mods.contains(&"meta"),
        }
    }

    /// From a GPUI keystroke: a printed letter or digit becomes its physical
    /// key, so the layout (AZERTY…) and Shift do not change the combination.
    #[must_use]
    pub fn from_keystroke(keystroke: &gpui::Keystroke) -> Self {
        let m = &keystroke.modifiers;
        let mut press = Self {
            key: alias(&keystroke.key.to_lowercase()).to_string(),
            ctrl: m.control,
            alt: m.alt,
            shift: m.shift,
            meta: m.platform,
        };
        let mut chars = keystroke.key.chars();
        if let (Some(ch), None) = (chars.next(), chars.next())
            && let Some(physical) = nexora_platform::keyboard::physical_key(ch)
        {
            press.key = physical.key.to_string();
            press.shift |= physical.shift;
        }
        press
    }

    /// The normalised combination, `None` for a modifier alone.
    #[must_use]
    pub fn combo(&self) -> Option<String> {
        if self.key.is_empty()
            || matches!(
                self.key.as_str(),
                "control" | "ctrl" | "alt" | "shift" | "meta" | "platform" | "os"
            )
        {
            return None;
        }
        let flags = [self.ctrl, self.alt, self.shift, self.meta];
        let mut out: Vec<&str> = MODIFIERS
            .iter()
            .zip(flags)
            .filter(|(_, on)| *on)
            .map(|(m, _)| *m)
            .collect();
        out.push(&self.key);
        Some(out.join("+"))
    }
}

/// A shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// Identifier, such as `palette.open`.
    pub id: String,
    /// Default keys, such as `Mod+K` or the chord `Mod+K Mod+S`.
    pub keys: String,
    /// Where it applies.
    pub scope: Scope,
    /// Translation key of its label (menus, tooltips, help).
    pub label_key: String,
    /// Still works when a text field has the focus.
    pub allow_in_input: bool,
    sequence: Vec<String>,
}

impl Shortcut {
    /// A shortcut; `mac` reads `Mod` as Cmd.
    ///
    /// # Errors
    ///
    /// [`InvalidKeys`].
    pub fn new(id: &str, keys: &str, scope: Scope, label_key: &str, mac: bool) -> Result<Self, InvalidKeys> {
        Ok(Self {
            id: id.into(),
            keys: keys.into(),
            scope,
            label_key: label_key.into(),
            allow_in_input: false,
            sequence: parse_sequence(keys, mac)?,
        })
    }

    /// Lets the shortcut work in text fields.
    #[must_use]
    pub fn in_input(mut self) -> Self {
        self.allow_in_input = true;
        self
    }

    /// The normalised combinations.
    #[must_use]
    pub fn sequence(&self) -> &[String] {
        &self.sequence
    }
}

/// Shortcuts of the same scope that share keys, or where one is the start of
/// a chord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    /// Keys of the shorter one.
    pub keys: String,
    /// Their scope.
    pub scope: Scope,
    /// Both identifiers, in registration order.
    pub ids: [String; 2],
}

/// What [`Registry::handle`] did with a key press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Run this shortcut; the key is consumed.
    Run(String),
    /// A chord started: the key is consumed, wait for the next one (or for
    /// [`Registry::pending_deadline`]).
    Pending,
    /// No shortcut, but the key ended an unfinished chord: consumed.
    Consumed,
    /// Not a shortcut: let the key through.
    Ignored,
}

impl Outcome {
    /// Whether the key press must not reach the focused element.
    #[must_use]
    pub fn consumed(&self) -> bool {
        !matches!(self, Outcome::Ignored)
    }
}

/// The registered shortcuts and the chord being typed.
#[derive(Debug, Default)]
pub struct Registry {
    shortcuts: Vec<Shortcut>,
    pending: Vec<String>,
    pending_exact: Option<String>,
    deadline: Option<Instant>,
}

impl Registry {
    /// Adds a shortcut, replacing one with the same identifier.
    pub fn register(&mut self, shortcut: Shortcut) {
        match self.shortcuts.iter_mut().find(|s| s.id == shortcut.id) {
            Some(existing) => *existing = shortcut,
            None => self.shortcuts.push(shortcut),
        }
    }

    /// Removes a shortcut.
    pub fn unregister(&mut self, id: &str) {
        self.shortcuts.retain(|s| s.id != id);
    }

    /// The shortcuts, in registration order.
    #[must_use]
    pub fn list(&self) -> &[Shortcut] {
        &self.shortcuts
    }

    /// The shortcut `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Shortcut> {
        self.shortcuts.iter().find(|s| s.id == id)
    }

    /// Conflicting shortcuts.
    #[must_use]
    pub fn conflicts(&self) -> Vec<Conflict> {
        let mut out = Vec::new();
        for (i, a) in self.shortcuts.iter().enumerate() {
            for b in &self.shortcuts[i + 1..] {
                if a.scope != b.scope || a.sequence.first() != b.sequence.first() {
                    continue;
                }
                let (short, long) = if a.sequence.len() <= b.sequence.len() {
                    (a, b)
                } else {
                    (b, a)
                };
                if short.sequence.iter().zip(&long.sequence).all(|(x, y)| x == y) {
                    out.push(Conflict {
                        keys: short.keys.clone(),
                        scope: a.scope,
                        ids: [a.id.clone(), b.id.clone()],
                    });
                }
            }
        }
        out
    }

    /// Handles a key press for the active scopes (most specific last).
    pub fn handle(
        &mut self,
        press: &KeyPress,
        scopes: &[Scope],
        in_text_field: bool,
        now: Instant,
    ) -> Outcome {
        let Some(combo) = press.combo() else {
            return Outcome::Ignored;
        };
        let mut typed = self.pending.clone();
        typed.push(combo);
        let innermost = scopes.last().copied().unwrap_or(Scope::Global);
        let candidates: Vec<&Shortcut> = self
            .shortcuts
            .iter()
            .filter(|s| {
                if !scopes.contains(&s.scope) {
                    return false;
                }
                if innermost == Scope::Terminal
                    && s.scope != Scope::Terminal
                    && !RESERVED_IN_TERMINAL.contains(&s.id.as_str())
                {
                    return false;
                }
                let first = s.sequence.first().map_or("", String::as_str);
                if in_text_field && !s.allow_in_input && !first.contains("ctrl") && !first.contains("meta") {
                    return false;
                }
                typed.len() <= s.sequence.len() && typed.iter().zip(&s.sequence).all(|(t, k)| t == k)
            })
            .collect();
        if candidates.is_empty() {
            let had_pending = !self.pending.is_empty();
            self.reset_pending();
            return if had_pending {
                Outcome::Consumed
            } else {
                Outcome::Ignored
            };
        }
        let rank = |s: &Shortcut| scopes.iter().position(|x| *x == s.scope).unwrap_or(0);
        let exact = candidates
            .iter()
            .filter(|s| s.sequence.len() == typed.len())
            .max_by_key(|s| rank(s))
            .map(|s| s.id.clone());
        let longer = candidates.iter().any(|s| s.sequence.len() > typed.len());
        if let (Some(id), false) = (&exact, longer) {
            self.reset_pending();
            return Outcome::Run(id.clone());
        }
        self.pending = typed;
        self.pending_exact = exact;
        self.deadline = Some(now + CHORD_TIMEOUT);
        Outcome::Pending
    }

    /// When the unfinished chord gives up, if one is being typed.
    #[must_use]
    pub fn pending_deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Ends the chord once its deadline is past: returns the shortcut typed
    /// so far, if one matches exactly.
    pub fn timeout(&mut self, now: Instant) -> Option<String> {
        if self.deadline.is_none_or(|d| now < d) {
            return None;
        }
        let exact = self.pending_exact.take();
        self.reset_pending();
        exact
    }

    /// Keys typed so far in an unfinished chord.
    #[must_use]
    pub fn pending_keys(&self) -> &[String] {
        &self.pending
    }

    /// Whether a key press starts a global shortcut reserved in the
    /// terminal: the terminal lets it through instead of sending it to the
    /// shell.
    #[must_use]
    pub fn is_reserved_in_terminal(&self, press: &KeyPress) -> bool {
        let Some(combo) = press.combo() else { return false };
        self.shortcuts
            .iter()
            .any(|s| RESERVED_IN_TERMINAL.contains(&s.id.as_str()) && s.sequence.first() == Some(&combo))
    }

    /// Whether a key press starts a shortcut of the terminal itself (tabs,
    /// panes, search).
    #[must_use]
    pub fn is_terminal_shortcut(&self, press: &KeyPress) -> bool {
        let Some(combo) = press.combo() else { return false };
        self.shortcuts
            .iter()
            .any(|s| s.scope == Scope::Terminal && s.sequence.first() == Some(&combo))
    }

    fn reset_pending(&mut self) {
        self.pending.clear();
        self.pending_exact = None;
        self.deadline = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(id: &str, keys: &str, scope: Scope) -> Shortcut {
        Shortcut::new(id, keys, scope, "x", false).unwrap()
    }

    fn ctrl(key: &str) -> KeyPress {
        KeyPress::new(key, &["ctrl"])
    }

    #[test]
    fn keys_are_normalised() {
        assert_eq!(normalize_combo("Shift+Mod+k", false).unwrap(), "ctrl+shift+k");
        assert_eq!(normalize_combo("Mod+K", true).unwrap(), "meta+k");
        assert_eq!(normalize_combo("Mod++", false).unwrap(), "ctrl++");
        assert_eq!(display_sequence("Mod++", false).unwrap(), [["ctrl", "+"]]);
        assert_eq!(
            parse_sequence("Mod+K  Mod+S", false).unwrap(),
            ["ctrl+k", "ctrl+s"]
        );
        assert_eq!(
            display_sequence("Mod+Shift+P", false).unwrap(),
            [["ctrl", "shift", "p"]]
        );
        assert_eq!(display_sequence("Esc", false).unwrap(), [["escape"]]);
        assert!(normalize_combo("Ctrl+Shift", false).is_err());
        assert_eq!(KeyPress::new("shift", &["shift"]).combo(), None);
    }

    #[test]
    fn runs_a_simple_shortcut() {
        let mut r = Registry::default();
        r.register(shortcut("a", "Mod+K", Scope::Global));
        let now = Instant::now();
        assert_eq!(
            r.handle(&ctrl("k"), &[Scope::Global], false, now),
            Outcome::Run("a".into())
        );
        assert_eq!(
            r.handle(&KeyPress::new("k", &[]), &[Scope::Global], false, now),
            Outcome::Ignored
        );
    }

    #[test]
    fn supports_chords() {
        let mut r = Registry::default();
        r.register(shortcut("c", "Mod+K Mod+S", Scope::Global));
        let now = Instant::now();
        assert_eq!(
            r.handle(&ctrl("k"), &[Scope::Global], false, now),
            Outcome::Pending
        );
        assert_eq!(r.pending_keys(), ["ctrl+k"]);
        assert_eq!(
            r.handle(&ctrl("s"), &[Scope::Global], false, now),
            Outcome::Run("c".into())
        );
        // A wrong second key ends the chord and is consumed.
        r.handle(&ctrl("k"), &[Scope::Global], false, now);
        assert_eq!(
            r.handle(&ctrl("x"), &[Scope::Global], false, now),
            Outcome::Consumed
        );
        assert_eq!(r.pending_keys(), &[] as &[String]);
    }

    #[test]
    fn the_short_shortcut_runs_after_the_chord_timeout() {
        let mut r = Registry::default();
        r.register(shortcut("s", "Mod+K", Scope::Global));
        r.register(shortcut("c", "Mod+K Mod+S", Scope::Global));
        let now = Instant::now();
        assert_eq!(
            r.handle(&ctrl("k"), &[Scope::Global], false, now),
            Outcome::Pending
        );
        assert_eq!(r.timeout(now + Duration::from_millis(1000)), None, "too early");
        assert_eq!(r.pending_deadline(), Some(now + CHORD_TIMEOUT));
        assert_eq!(r.timeout(now + Duration::from_secs(2)), Some("s".into()));
        assert_eq!(r.pending_deadline(), None);
        assert_eq!(
            r.conflicts(),
            [Conflict {
                keys: "Mod+K".into(),
                scope: Scope::Global,
                ids: ["s".into(), "c".into()]
            }]
        );
    }

    #[test]
    fn the_most_specific_scope_wins() {
        let mut r = Registry::default();
        r.register(shortcut("g", "Mod+F", Scope::Global));
        r.register(shortcut("v", "Mod+F", Scope::View));
        assert_eq!(
            r.handle(&ctrl("f"), &[Scope::Global, Scope::View], false, Instant::now()),
            Outcome::Run("v".into())
        );
        assert_eq!(
            r.handle(&ctrl("f"), &[Scope::Dialog], false, Instant::now()),
            Outcome::Ignored,
            "a dialog isolates"
        );
    }

    #[test]
    fn the_terminal_captures_keys_except_reserved_ones() {
        let mut r = Registry::default();
        r.register(shortcut("palette.open", "Mod+K", Scope::Global));
        r.register(shortcut("nav.tasks", "Mod+T", Scope::Global));
        r.register(shortcut("terminal.split", "Mod+Shift+D", Scope::Terminal));
        let scopes = [Scope::Global, Scope::Terminal];
        let now = Instant::now();
        assert_eq!(r.handle(&ctrl("t"), &scopes, false, now), Outcome::Ignored);
        assert_eq!(
            r.handle(&ctrl("k"), &scopes, false, now),
            Outcome::Run("palette.open".into())
        );
        assert!(r.is_reserved_in_terminal(&ctrl("k")));
        assert!(!r.is_reserved_in_terminal(&ctrl("t")));
        assert!(!r.is_reserved_in_terminal(&KeyPress::new("k", &[])));
        assert!(r.is_terminal_shortcut(&KeyPress::new("d", &["ctrl", "shift"])));
    }

    #[test]
    fn plain_keys_are_ignored_in_text_fields() {
        let mut r = Registry::default();
        r.register(shortcut("q", "?", Scope::Global));
        r.register(shortcut("find", "Mod+F", Scope::Global));
        r.register(shortcut("close", "Esc", Scope::Global).in_input());
        let now = Instant::now();
        assert_eq!(
            r.handle(&KeyPress::new("?", &[]), &[Scope::Global], true, now),
            Outcome::Ignored
        );
        assert_eq!(
            r.handle(&ctrl("f"), &[Scope::Global], true, now),
            Outcome::Run("find".into())
        );
        assert_eq!(
            r.handle(&KeyPress::new("escape", &[]), &[Scope::Global], true, now),
            Outcome::Run("close".into())
        );
    }

    #[test]
    fn register_replaces_and_unregister_removes() {
        let mut r = Registry::default();
        r.register(shortcut("a", "Mod+K", Scope::Global));
        r.register(shortcut("a", "Mod+J", Scope::Global));
        assert_eq!(r.list().len(), 1);
        assert_eq!(r.get("a").unwrap().sequence(), ["ctrl+j"]);
        r.unregister("a");
        assert_eq!(r.list(), &[]);
    }

    #[test]
    fn keystrokes_use_physical_keys() {
        let press = KeyPress::from_keystroke(&gpui::Keystroke::parse("ctrl-escape").unwrap());
        assert_eq!(press.combo().as_deref(), Some("ctrl+escape"));
        // A letter typed on this machine's layout lands on a letter key.
        let press = KeyPress::from_keystroke(&gpui::Keystroke::parse("ctrl-k").unwrap());
        assert!(
            press.ctrl && press.key.len() == 1 && press.key.chars().all(|c| c.is_ascii_alphanumeric()),
            "{press:?}"
        );
    }
}
