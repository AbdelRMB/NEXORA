//! The shortcuts the user changed: what they are made of, what they
//! replace, and the file they travel in. Kept in `shortcuts.custom`, as
//! `{"<command>": "<keys>"}`; empty keys take the shortcut away.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{App, Global, Window};
use nexora_ui::shortcuts::{KeyPress, Registry, Shortcut, normalize_combo, parse_sequence};

use crate::commands::{Action, Command};
use crate::shell::AppShortcuts;

/// The keys changed, by command.
pub(crate) type Changed = BTreeMap<String, String>;

/// A shortcut is one combination, or a chord of two.
pub(crate) const MAX_COMBOS: usize = 2;
/// The largest file read.
pub(crate) const MAX_FILE: u64 = 64 * 1024;
/// The version of the file written.
const VERSION: u64 = 1;

/// Keys every text field, or the zoom, answers to.
const TAKEN: [&str; 13] = [
    "ctrl+a",
    "ctrl+c",
    "ctrl+v",
    "ctrl+x",
    "ctrl+y",
    "ctrl+z",
    "ctrl+shift+z",
    "ctrl++",
    "ctrl+=",
    "ctrl+-",
    "ctrl+0",
    "alt+f4",
    "ctrl+alt+delete",
];

/// Why keys cannot be a shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Not keys, or too many.
    Invalid,
    /// A key alone would be typed.
    Alone,
    /// Copy, paste, zoom…
    Taken,
}

/// Whether `keys` can be a shortcut.
pub(crate) fn check(keys: &str) -> Result<(), Refusal> {
    let combos = parse_sequence(keys, cfg!(target_os = "macos")).map_err(|_| Refusal::Invalid)?;
    if combos.is_empty() || combos.len() > MAX_COMBOS {
        return Err(Refusal::Invalid);
    }
    let first = &combos[0];
    let held = ["ctrl+", "alt+", "meta+"].iter().any(|m| first.contains(m));
    let function = first
        .rsplit('+')
        .next()
        .and_then(|k| k.strip_prefix('f'))
        .is_some_and(|n| n.parse::<u8>().is_ok());
    if !held && !function {
        return Err(Refusal::Alone);
    }
    if TAKEN.contains(&first.as_str()) {
        return Err(Refusal::Taken);
    }
    Ok(())
}

/// The keys changed, from the setting: what cannot be used is left out.
pub(crate) fn read(setting: &str) -> Changed {
    let mut changed: Changed = serde_json::from_str(setting).unwrap_or_default();
    changed.retain(|_, keys| keys.is_empty() || check(keys).is_ok());
    changed
}

/// The setting for `changed`.
pub(crate) fn write(changed: &Changed) -> String {
    if changed.is_empty() {
        String::new()
    } else {
        serde_json::to_string(changed).unwrap_or_default()
    }
}

/// The file for `changed`.
pub(crate) fn export(changed: &Changed) -> String {
    let file = serde_json::json!({ "version": VERSION, "shortcuts": changed });
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// The keys changed of a file, those of `commands` only, and how many lines
/// were left out; `None` when it is not such a file.
pub(crate) fn import(text: &str, commands: &[Command]) -> Option<(Changed, usize)> {
    let file: serde_json::Value = serde_json::from_str(text).ok()?;
    if file.get("version")?.as_u64()? != VERSION {
        return None;
    }
    let mut left_out = 0;
    let mut changed = Changed::new();
    for (id, keys) in file.get("shortcuts")?.as_object()? {
        let known = commands.iter().any(|c| c.id == *id);
        match keys.as_str() {
            Some(keys) if known && (keys.is_empty() || check(keys).is_ok()) => {
                changed.insert(id.clone(), keys.to_string());
            }
            _ => left_out += 1,
        }
    }
    Some((changed, left_out))
}

/// The keys of a command: those chosen, else its own; `None` without any.
pub(crate) fn keys_for<'a>(command: &'a Command, changed: &'a Changed) -> Option<&'a str> {
    match changed.get(&command.id) {
        Some(keys) => (!keys.is_empty()).then_some(keys.as_str()),
        None => command.keys,
    }
}

/// Gives their shortcut to the commands.
pub(crate) fn register(registry: &mut Registry, commands: &[Command], changed: &Changed) {
    let mac = cfg!(target_os = "macos");
    for command in commands {
        let Some(keys) = keys_for(command, changed) else {
            registry.unregister(&command.id);
            continue;
        };
        match Shortcut::new(&command.id, keys, command.scope, command.title.key(), mac) {
            // Back and forward: no text field uses Alt and an arrow.
            Ok(shortcut) if matches!(command.action, Action::Back | Action::Forward) => {
                registry.register(shortcut.in_input());
            }
            Ok(shortcut) => registry.register(shortcut),
            Err(e) => tracing::warn!(error = %e, id = %command.id, "shortcut ignored"),
        }
    }
}

/// The shortcuts of the application follow `changed`.
pub(crate) fn apply(commands: &[Command], changed: &Changed, cx: &mut App) {
    register(&mut cx.default_global::<AppShortcuts>().0, commands, changed);
}

/// The commands other than `id` that `keys` would also start, or keep from
/// starting.
pub(crate) fn rivals<'a>(
    commands: &'a [Command],
    changed: &Changed,
    id: &str,
    keys: &str,
) -> Vec<&'a Command> {
    let mac = cfg!(target_os = "macos");
    let Some(me) = commands.iter().find(|c| c.id == id) else {
        return Vec::new();
    };
    let Ok(mine) = parse_sequence(keys, mac) else {
        return Vec::new();
    };
    commands
        .iter()
        .filter(|c| c.id != id && c.scope == me.scope)
        .filter(|c| {
            keys_for(c, changed)
                .and_then(|k| parse_sequence(k, mac).ok())
                .is_some_and(|other| mine.iter().zip(&other).all(|(a, b)| a == b))
        })
        .collect()
}

/// A press, as a combination to keep: `Ctrl+Shift+K`.
pub(crate) fn typed(press: &KeyPress) -> Option<String> {
    let combo = press.combo()?;
    normalize_combo(&combo, false).ok()
}

/// What the keys are given to while a shortcut is typed in the settings:
/// nothing else answers to them.
pub(crate) type Listener = Rc<dyn Fn(&KeyPress, &mut Window, &mut App)>;

/// Set while a shortcut is typed.
#[derive(Default)]
pub(crate) struct Capture(pub(crate) Option<Listener>);

impl Global for Capture {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_would_be_typed_or_are_taken_are_refused() {
        assert_eq!(check("ctrl+shift+k"), Ok(()));
        assert_eq!(check("Mod+K Mod+S"), Ok(()));
        assert_eq!(check("f5"), Ok(()));
        assert_eq!(check("k"), Err(Refusal::Alone));
        assert_eq!(check("shift+k"), Err(Refusal::Alone));
        assert_eq!(check("ctrl+c"), Err(Refusal::Taken));
        assert_eq!(check(""), Err(Refusal::Invalid));
        assert_eq!(check("ctrl+a ctrl+b ctrl+c"), Err(Refusal::Invalid));
    }

    #[test]
    fn changes_replace_remove_and_give_back_shortcuts() {
        let commands = crate::commands::all();
        let mut registry = Registry::default();
        let changed = read(r#"{"palette.open":"ctrl+shift+y","shortcuts.help":"","x":"a"}"#);
        assert_eq!(changed.len(), 2, "a key alone is left out");
        register(&mut registry, &commands, &changed);
        assert_eq!(registry.get("palette.open").unwrap().keys, "ctrl+shift+y");
        assert!(registry.get("shortcuts.help").is_none());
        register(&mut registry, &commands, &Changed::new());
        assert_eq!(registry.get("palette.open").unwrap().keys, "Mod+K");
        assert!(registry.get("shortcuts.help").is_some());
        assert_eq!(read(&write(&changed)), changed);
        assert_eq!(read("not json"), Changed::new());
    }

    #[test]
    fn rivals_share_keys_or_the_start_of_a_chord() {
        let commands = crate::commands::all();
        let none = Changed::new();
        let ids = |keys: &str, changed: &Changed| -> Vec<String> {
            rivals(&commands, changed, "shortcuts.help", keys)
                .iter()
                .map(|c| c.id.clone())
                .collect()
        };
        assert_eq!(ids("ctrl+k", &none), ["palette.open"]);
        assert_eq!(ids("ctrl+k ctrl+s", &none), ["palette.open"]);
        assert_eq!(ids("ctrl+alt+f9", &none), Vec::<String>::new());
        let away = Changed::from([("palette.open".to_string(), String::new())]);
        assert_eq!(ids("ctrl+k", &away), Vec::<String>::new());
    }

    #[test]
    fn a_file_comes_back_without_what_is_unknown() {
        let commands = crate::commands::all();
        let changed = Changed::from([
            ("palette.open".to_string(), "ctrl+shift+y".to_string()),
            ("shortcuts.help".to_string(), String::new()),
        ]);
        assert_eq!(import(&export(&changed), &commands), Some((changed, 0)));
        let odd = r#"{"version":1,"shortcuts":{"nope":"ctrl+k","palette.open":"k","shortcuts.help":3}}"#;
        assert_eq!(import(odd, &commands), Some((Changed::new(), 3)));
        assert_eq!(import(r#"{"version":2,"shortcuts":{}}"#, &commands), None);
        assert_eq!(import("[]", &commands), None);
    }
}
