//! An example of extension: a page with a field, a button and a table, a
//! command that sends a notification, and a counter that is kept.

use std::collections::BTreeMap;

use nexora_extension::{Extension, Nexora, Refused, Reply, export};

struct Hello;

/// How many greetings were made.
fn count(nexora: &Nexora) -> Result<u32, Refused> {
    let kept = nexora.get("greetings")?;
    Ok(kept.and_then(|n| n.parse().ok()).unwrap_or_default())
}

fn page(nexora: &Nexora, name: &str) -> Result<Reply, Refused> {
    let projects = nexora.projects()?;
    let rows: Vec<Vec<String>> = projects.into_iter().map(|p| vec![p.name]).collect();
    let greetings = nexora.text("Greetings so far:", "Saluts jusqu’ici :");
    Ok(Reply::page()
        .heading(nexora.text("Hello from an extension", "Bonjour d’une extension"))
        .text(&format!("{greetings} {}", count(nexora)?))
        .input("name", nexora.text("Your name", "Votre nom"), name)
        .button("greet", nexora.text("Say hello", "Dire bonjour"))
        .heading(nexora.text("Your projects", "Vos projets"))
        .table(&[nexora.text("Name", "Nom")], &rows))
}

fn greet(nexora: &Nexora, name: &str) -> Result<(), Refused> {
    let hello = nexora.text("Hello", "Bonjour");
    nexora.set("greetings", &(count(nexora)? + 1).to_string())?;
    nexora.notify(&format!("{hello} {name}"))
}

/// A permission taken back is not a defect: it is said.
fn or_refusal(result: Result<Reply, Refused>) -> Reply {
    result.unwrap_or_else(|Refused(code)| Reply::message(code))
}

impl Extension for Hello {
    fn command(nexora: &Nexora, _: &str) -> Reply {
        let done = nexora.text("Done.", "C’est fait.");
        or_refusal(greet(nexora, "NEXORA").map(|()| Reply::message(done)))
    }

    fn view(nexora: &Nexora, _: &str) -> Reply {
        or_refusal(page(nexora, ""))
    }

    fn action(nexora: &Nexora, _: &str, _: &str, values: &BTreeMap<String, String>) -> Reply {
        let name = values.get("name").map_or("", |n| n.trim());
        or_refusal(greet(nexora, name).and_then(|()| page(nexora, name)))
    }
}

export!(Hello);
