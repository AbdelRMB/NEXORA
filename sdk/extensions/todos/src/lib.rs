//! Lists the comments of a project that say something is left to do.

use std::collections::BTreeMap;

use nexora_extension::{Extension, Nexora, Refused, Reply, Value, export, json};

/// Files read for one search: the application answers 200 calls.
const MAX_FILES: usize = 190;
/// Lines shown.
const MAX_FOUND: usize = 500;
const MARKS: [&str; 3] = ["TODO", "FIXME", "HACK"];
/// The end of the names of the files searched.
const CODE: &[&str] = &[
    "rs", "go", "py", "rb", "php", "java", "kt", "swift", "c", "h", "cpp", "hpp", "cs", "js", "jsx", "ts",
    "tsx", "vue", "svelte", "css", "scss", "html", "sql", "sh", "ps1", "lua", "dart", "toml", "yml", "yaml",
];

struct Todos;

/// The mark of a line and what follows it: `TODO` alone is one, `TODOS`
/// is a word.
fn mark(line: &str) -> Option<(&'static str, &str)> {
    MARKS.into_iter().find_map(|mark| {
        let at = line.find(mark)?;
        let after = &line[at + mark.len()..];
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let alone = !line[..at].ends_with(word) && !after.starts_with(word);
        alone.then(|| (mark, after.trim_start_matches([':', ' ', '-']).trim_end()))
    })
}

fn is_code(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, end)| CODE.contains(&end))
}

fn choose(nexora: &Nexora) -> Result<Reply, Refused> {
    let projects = nexora.projects()?;
    let page = Reply::page().text(nexora.text(
        "Choose the project to search.",
        "Choisissez le projet à parcourir.",
    ));
    // A page holds 300 blocks.
    Ok(projects
        .iter()
        .take(250)
        .fold(page, |page, p| page.button(&p.id, &p.name)))
}

fn search(nexora: &Nexora, project: &str) -> Result<Reply, Refused> {
    let files = nexora.call(&json!({ "call": "files.list", "project": project }))?;
    let all = files.as_array().into_iter().flatten();
    let code: Vec<&str> = all.filter_map(Value::as_str).filter(|p| is_code(p)).collect();
    let mut rows = Vec::new();
    for path in code.iter().take(MAX_FILES) {
        let read = json!({ "call": "files.read", "project": project, "path": path });
        // Too large or not text: the others are still searched.
        let Ok(text) = nexora.call(&read) else { continue };
        let lines = text.as_str().unwrap_or_default().lines().enumerate();
        rows.extend(lines.filter_map(|(n, line)| {
            let (mark, text) = mark(line)?;
            let text: String = text.chars().take(200).collect();
            Some(vec![mark.to_string(), text, format!("{path}:{}", n + 1)])
        }));
    }
    let found = rows.len();
    rows.truncate(MAX_FOUND);
    let mut page = Reply::page().button("back", nexora.text("Another project", "Un autre projet"));
    page = if rows.is_empty() {
        page.text(nexora.text("Nothing left to do.", "Rien à faire."))
    } else {
        page.text(&format!("{} {found}", nexora.text("Found:", "Trouvés :")))
            .table(
                &[
                    nexora.text("Kind", "Type"),
                    nexora.text("Text", "Texte"),
                    nexora.text("Place", "Endroit"),
                ],
                &rows,
            )
    };
    if code.len() > MAX_FILES {
        let said = nexora.text(
            "Only the first files were searched. Files not searched:",
            "Seuls les premiers fichiers ont été parcourus. Fichiers non parcourus :",
        );
        page = page.block(json!({ "type": "text", "muted": true,
            "text": format!("{said} {}", code.len() - MAX_FILES) }));
    }
    Ok(page)
}

fn or_refusal(result: Result<Reply, Refused>) -> Reply {
    result.unwrap_or_else(|Refused(code)| Reply::message(code))
}

impl Extension for Todos {
    fn command(_: &Nexora, _: &str) -> Reply {
        Reply::default()
    }

    fn view(nexora: &Nexora, _: &str) -> Reply {
        or_refusal(choose(nexora))
    }

    fn action(nexora: &Nexora, _: &str, id: &str, _: &BTreeMap<String, String>) -> Reply {
        or_refusal(if id == "back" {
            choose(nexora)
        } else {
            search(nexora, id)
        })
    }
}

export!(Todos);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_a_word_of_its_own() {
        assert_eq!(mark("// TODO: one more"), Some(("TODO", "one more")));
        assert_eq!(mark("# FIXME(ann) later "), Some(("FIXME", "(ann) later")));
        assert_eq!(mark("let TODOS = 1;"), None);
        assert_eq!(mark("MY_TODO"), None);
        assert!(is_code("src/a.rs") && !is_code("a.png") && !is_code("rs"));
    }
}
