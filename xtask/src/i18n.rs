//! Translations: checks of the Fluent catalogues of
//! `crates/nexora-i18n/locales/<lang>/<ns>.ftl` (`i18n-check`) and extraction
//! of the keys used by the code (`i18n-extract`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::tools;

/// The language the others are translated from.
const SOURCE: &str = "en";
/// Languages that must be complete. Any other folder of the catalogues is a
/// translation that can be partial: English is shown for what it lacks.
const COMPLETE: [&str; 2] = [SOURCE, "fr"];

/// Folder of the Fluent catalogues.
fn locales_dir() -> PathBuf {
    tools::root().join("crates/nexora-i18n/locales")
}

fn sorted_files(dir: &Path, extension: &str) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == extension))
        .collect();
    files.sort();
    Ok(files)
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

// ------------------------------------------------------------ Fluent reader

/// A message of a Fluent catalogue, as far as the checks need it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// The value, continuation lines included.
    pub value: String,
}

/// Reads the messages of a Fluent file: `id = value` and its indented
/// continuation lines. Comments and blank lines are skipped.
#[must_use]
pub fn read_fluent(text: &str) -> BTreeMap<String, Entry> {
    let mut out = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if line.starts_with(' ') {
            if let Some(id) = &current
                && let Some(entry) = out.get_mut(id)
            {
                let entry: &mut Entry = entry;
                entry.value.push('\n');
                entry.value.push_str(line.trim());
            }
            continue;
        }
        if let Some((id, value)) = line.split_once('=') {
            let id = id.trim().to_string();
            out.insert(
                id.clone(),
                Entry {
                    value: value.trim().to_string(),
                },
            );
            current = Some(id);
        }
    }
    out
}

/// The variables (`$name`) of a Fluent value.
#[must_use]
pub fn fluent_variables(value: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = value;
    while let Some(i) = rest.find('$') {
        rest = &rest[i + 1..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if !name.is_empty() {
            out.insert(name);
        }
    }
    out
}

/// Whether a value translates nothing: empty, or only the empty literal.
fn is_empty_value(value: &str) -> bool {
    let v = value.trim();
    v.is_empty() || v == "{\"\"}"
}

/// Every catalogue: language → namespace → messages.
type Catalogues = BTreeMap<String, BTreeMap<String, BTreeMap<String, Entry>>>;

fn read_catalogues() -> Result<Catalogues, String> {
    let mut out = Catalogues::new();
    let folders = fs::read_dir(locales_dir()).map_err(|e| e.to_string())?;
    for dir in folders
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
    {
        let lang = stem(&dir);
        let mut namespaces = BTreeMap::new();
        for file in sorted_files(&dir, "ftl")? {
            let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            namespaces.insert(stem(&file), read_fluent(&text));
        }
        out.insert(lang, namespaces);
    }
    Ok(out)
}

// ----------------------------------------------------------- Keys in code

/// The translation keys written in Rust source: `msg!("key"…)`.
/// A prefix (`msg_prefix!("common-errors-")`)
/// marks every key that starts with it as used.
#[must_use]
pub fn keys_in_source(source: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut keys = BTreeSet::new();
    let mut prefixes = BTreeSet::new();
    for marker in ["msg!(\"", "msg_prefix!(\""] {
        let mut rest = source;
        while let Some(i) = rest.find(marker) {
            // `xmsg!(` is another macro.
            let preceded = rest[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            rest = &rest[i + marker.len()..];
            let Some(end) = rest.find('"') else { break };
            if preceded {
                continue;
            }
            let key = &rest[..end];
            if marker == "msg_prefix!(\"" {
                prefixes.insert(key.to_string());
            } else {
                keys.insert(key.to_string());
            }
        }
    }
    (keys, prefixes)
}

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn used_keys() -> Result<(BTreeSet<String>, BTreeSet<String>), String> {
    let mut files = Vec::new();
    rust_sources(&tools::root().join("crates"), &mut files);
    let mut keys = BTreeSet::new();
    let mut prefixes = BTreeSet::new();
    for file in files {
        // The i18n crate documents the macros with examples.
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let (k, p) = keys_in_source(&text);
        keys.extend(k);
        prefixes.extend(p);
    }
    Ok((keys, prefixes))
}

// ------------------------------------------------------------------ Checks

/// The problems of the catalogues against each other and the keys used.
#[must_use]
pub fn problems(catalogues: &Catalogues, used: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    let source = SOURCE;
    let empty = BTreeMap::new();
    let all = |lang: &str| -> BTreeMap<String, Entry> {
        catalogues
            .get(lang)
            .unwrap_or(&empty)
            .values()
            .flat_map(|ns| ns.iter().map(|(k, v)| (k.clone(), v.clone())))
            .collect()
    };
    let reference = all(source);
    for lang in catalogues.keys().map(String::as_str) {
        let messages = all(lang);
        let namespaces: BTreeSet<&String> = catalogues
            .get(lang)
            .map_or_else(BTreeSet::new, |n| n.keys().collect());
        let source_namespaces: BTreeSet<&String> = catalogues
            .get(source)
            .map_or_else(BTreeSet::new, |n| n.keys().collect());
        for ns in source_namespaces.difference(&namespaces) {
            out.push(format!("{lang}: namespace `{ns}` is missing"));
        }
        for (id, entry) in &messages {
            if is_empty_value(&entry.value) {
                out.push(format!("{lang}: `{id}` is empty"));
            }
            match reference.get(id) {
                None if lang != source => out.push(format!("{lang}: `{id}` does not exist in {source}")),
                Some(r) if lang != source => {
                    let (a, b) = (fluent_variables(&r.value), fluent_variables(&entry.value));
                    if a != b {
                        out.push(format!(
                            "{lang}: `{id}` uses the variables {b:?}, {source} uses {a:?}"
                        ));
                    }
                }
                _ => {}
            }
        }
        if !COMPLETE.contains(&lang) {
            continue;
        }
        for id in reference.keys().filter(|id| !messages.contains_key(*id)) {
            out.push(format!("{lang}: `{id}` is missing"));
        }
        for key in used.iter().filter(|k| !messages.contains_key(*k)) {
            out.push(format!("{lang}: `{key}` is used by the code but not defined"));
        }
    }
    out
}

/// The languages that need not be complete, and how much they translate.
fn partial(catalogues: &Catalogues) -> Vec<(String, usize)> {
    let count = |lang: &str| -> usize {
        catalogues
            .get(lang)
            .map_or(0, |n| n.values().map(BTreeMap::len).sum())
    };
    let all = count(SOURCE).max(1);
    catalogues
        .keys()
        .filter(|l| !COMPLETE.contains(&l.as_str()))
        .map(|l| (l.clone(), count(l) * 100 / all))
        .collect()
}

/// `cargo xtask i18n-check`. With `--unused`, also lists the keys no Rust
/// code uses yet (informative while the views are being ported).
pub fn check(list_unused: bool) -> Result<(), String> {
    let catalogues = read_catalogues()?;
    let (used, prefixes) = used_keys()?;
    let mut found = problems(&catalogues, &used);
    found.extend(guide_problems(&guide("en")?, &guide("fr")?));
    if list_unused {
        let defined: BTreeSet<String> = catalogues
            .get(SOURCE)
            .into_iter()
            .flat_map(|n| n.values().flat_map(|m| m.keys().cloned()))
            .collect();
        let unused: Vec<&String> = defined
            .iter()
            .filter(|k| !used.contains(*k) && !prefixes.iter().any(|p| k.starts_with(p.as_str())))
            .collect();
        println!(
            "{} of {} keys are not used by Rust code yet",
            unused.len(),
            defined.len()
        );
        for key in unused {
            println!("  {key}");
        }
    }
    if found.is_empty() {
        println!("i18n: catalogues are complete in {}", COMPLETE.join(" and "));
        for (lang, percent) in partial(&catalogues) {
            println!("i18n: {lang} is translated at {percent} %");
        }
        Ok(())
    } else {
        for problem in &found {
            eprintln!("  {problem}");
        }
        Err(format!("{} translation problem(s)", found.len()))
    }
}

/// `cargo xtask i18n-extract`: adds every key used by the code and defined
/// nowhere to `<namespace>.ftl` of every language, with an empty value, so
/// that `i18n-check` fails until both translations are written.
pub fn extract() -> Result<(), String> {
    let catalogues = read_catalogues()?;
    let (used, _) = used_keys()?;
    let mut added = 0;
    for lang in COMPLETE {
        let defined: BTreeSet<String> = catalogues
            .get(lang)
            .into_iter()
            .flat_map(|n| n.values().flat_map(|m| m.keys().cloned()))
            .collect();
        for key in used.iter().filter(|k| !defined.contains(*k)) {
            let Some((ns, _)) = key.split_once('-') else {
                return Err(format!("`{key}` has no namespace prefix"));
            };
            let file = locales_dir().join(lang).join(format!("{ns}.ftl"));
            let mut text = fs::read_to_string(&file).unwrap_or_default();
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            let _ = writeln!(text, "{key} = {{\"\"}}");
            fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            added += 1;
        }
    }
    println!("{added} message(s) added; write them in every language, then run `cargo xtask i18n-check`");
    Ok(())
}

/// The pages of the user guide in `lang`, by file name.
fn guide(lang: &str) -> Result<BTreeMap<String, String>, String> {
    let dir = tools::root().join("docs").join("user").join(lang);
    let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut pages = BTreeMap::new();
    for entry in entries.flatten() {
        let text = fs::read_to_string(entry.path()).map_err(|e| e.to_string())?;
        pages.insert(entry.file_name().to_string_lossy().into_owned(), text);
    }
    Ok(pages)
}

/// Where the two versions of the user guide went apart: a page in one
/// language only, or not the same titles, list entries and table rows.
fn guide_problems(en: &BTreeMap<String, String>, fr: &BTreeMap<String, String>) -> Vec<String> {
    let shape = |text: &str| -> Vec<char> {
        text.lines()
            .filter_map(|l| {
                let first = l.chars().next()?;
                (first.is_ascii_digit() || "#|->".contains(first)).then_some(if first.is_ascii_digit() {
                    '1'
                } else {
                    first
                })
            })
            .collect()
    };
    let names: BTreeSet<&String> = en.keys().chain(fr.keys()).collect();
    names
        .into_iter()
        .filter_map(|name| match (en.get(name), fr.get(name)) {
            (Some(a), Some(b)) if shape(a) == shape(b) => None,
            (Some(_), Some(_)) => Some(format!(
                "user guide, {name}: titles, lists or tables differ between English and French"
            )),
            _ => Some(format!("user guide, {name}: exists in one language only")),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_guides_keep_the_same_shape() {
        let page = |text: &str| BTreeMap::from([("a.md".to_string(), text.to_string())]);
        let en = page("# A\n\nText.\n- one\n1. first\n");
        let same = page("# B\nTexte.\n\n- un\n1. premier\n");
        assert_eq!(guide_problems(&en, &same), Vec::<String>::new());
        assert_eq!(guide_problems(&en, &page("# B\n- un\n- deux\n")).len(), 1);
        assert_eq!(guide_problems(&en, &BTreeMap::new()).len(), 1);
    }

    #[test]
    fn keys_are_found_in_source_and_prefixes_kept_apart() {
        let src = r#"let a = msg!("ui-dialog-close"); msg!("ui-x", n = 1); msg_prefix!("common-errors-"); xmsg!("no");"#;
        let (keys, prefixes) = keys_in_source(src);
        assert_eq!(
            keys,
            BTreeSet::from(["ui-dialog-close".to_string(), "ui-x".to_string()])
        );
        assert_eq!(prefixes, BTreeSet::from(["common-errors-".to_string()]));
    }

    #[test]
    fn the_reader_and_the_checks_find_missing_empty_and_different_messages() {
        let en = read_fluent("# c\na = Hi { $name }\nb =\n    { $n ->\n       *[other] x\n    }\nc = ok\n");
        assert_eq!(
            fluent_variables(&en["b"].value),
            BTreeSet::from(["n".to_string()])
        );
        let fr = read_fluent("a = Salut\nb = {\"\"}\nd = en trop\n");
        let catalogues = Catalogues::from([
            ("en".to_string(), BTreeMap::from([("ns".to_string(), en)])),
            ("fr".to_string(), BTreeMap::from([("ns".to_string(), fr)])),
        ]);
        let found = problems(&catalogues, &BTreeSet::from(["zz".to_string()]));
        let has = |s: &str| found.iter().any(|p| p.contains(s));
        assert!(has("fr: `a` uses the variables"), "{found:?}");
        assert!(has("fr: `b` is empty"));
        assert!(has("fr: `c` is missing"));
        assert!(has("fr: `d` does not exist in en"));
        assert!(has("en: `zz` is used by the code"));
        // Another language may lack messages, never have wrong ones.
        let mut catalogues = catalogues;
        let de = read_fluent("a = Hallo\n");
        catalogues.insert("de".into(), BTreeMap::from([("ns".to_string(), de)]));
        let found = problems(&catalogues, &BTreeSet::new());
        let german: Vec<_> = found.iter().filter(|p| p.starts_with("de")).collect();
        assert_eq!(german.len(), 1, "{german:?}");
        assert!(german[0].contains("uses the variables"));
        assert_eq!(partial(&catalogues), [("de".to_string(), 33)]);
    }
}
