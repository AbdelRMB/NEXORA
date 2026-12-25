//! Shows the projects whose work is not all committed and pushed.

use std::collections::BTreeMap;

use nexora_extension::{Extension, Nexora, Refused, Reply, Value, export, json};

/// Projects asked about: the application answers 200 calls.
const MAX_PROJECTS: usize = 190;

struct Pending;

/// The line of a project, unless all of it is committed and pushed.
fn line(name: &str, status: &Value) -> Option<Vec<String>> {
    let count = |key: &str| status[key].as_u64().unwrap_or_default();
    let changes = count("staged") + count("unstaged") + count("untracked") + count("conflicts");
    let (ahead, behind) = (count("ahead"), count("behind"));
    (changes + ahead + behind > 0).then(|| {
        let shown = |n: u64| if n == 0 { String::new() } else { n.to_string() };
        vec![
            name.to_string(),
            status["branch"].as_str().unwrap_or_default().to_string(),
            shown(changes),
            shown(ahead),
            shown(behind),
        ]
    })
}

fn page(nexora: &Nexora) -> Result<Reply, Refused> {
    let projects = nexora.projects()?;
    let rows: Vec<_> = projects
        .iter()
        .take(MAX_PROJECTS)
        .filter_map(|p| {
            // Not a repository, or its folder is away: nothing to say.
            let status = nexora.call(&json!({ "call": "git.status", "project": p.id }));
            line(&p.name, &status.ok()?)
        })
        .collect();
    let page = Reply::page().button("refresh", nexora.text("Look again", "Regarder à nouveau"));
    Ok(if rows.is_empty() {
        page.text(nexora.text(
            "Everything is committed and pushed.",
            "Tout est commité et envoyé.",
        ))
    } else {
        page.table(
            &[
                nexora.text("Project", "Projet"),
                nexora.text("Branch", "Branche"),
                nexora.text("Changes", "Changements"),
                nexora.text("To push", "À envoyer"),
                nexora.text("To pull", "À récupérer"),
            ],
            &rows,
        )
    })
}

impl Extension for Pending {
    fn command(_: &Nexora, _: &str) -> Reply {
        Reply::default()
    }

    fn view(nexora: &Nexora, _: &str) -> Reply {
        page(nexora).unwrap_or_else(|Refused(code)| Reply::message(code))
    }

    fn action(nexora: &Nexora, view: &str, _: &str, _: &BTreeMap<String, String>) -> Reply {
        Self::view(nexora, view)
    }
}

export!(Pending);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unfinished_work_has_a_line() {
        let clean = json!({ "branch": "main", "staged": 0, "unstaged": 0, "ahead": null });
        assert_eq!(line("a", &clean), None);
        let busy = json!({ "branch": "main", "staged": 1, "untracked": 2, "ahead": 3, "behind": 0 });
        assert_eq!(line("a", &busy).unwrap(), ["a", "main", "3", "3", ""]);
    }
}
