//! The quick entry of a task on one line: `Write the docs !high #writing
//! @nexora tomorrow`. Words are read in English and in French, whatever the
//! language of the interface.

use crate::day::Day;
use crate::model::Priority;

/// What a quick entry says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quick {
    /// What is left once the rest is taken out.
    pub title: String,
    /// `!high`.
    pub priority: Option<Priority>,
    /// The last word, when it is a day.
    pub due: Option<Day>,
    /// `#name`, once each.
    pub tags: Vec<String>,
    /// `@name`, as typed.
    pub project: Option<String>,
}

fn priority(word: &str) -> Option<Priority> {
    Some(match word.to_lowercase().as_str() {
        "urgent" | "urgente" => Priority::Urgent,
        "high" | "haute" => Priority::High,
        "medium" | "moyenne" => Priority::Medium,
        "low" | "basse" => Priority::Low,
        _ => return None,
    })
}

/// The day of `word`: a date, a day of the week (the next one), `+3`.
#[must_use]
pub fn day(word: &str, today: Day) -> Option<Day> {
    const WEEK: [[&str; 2]; 7] = [
        ["monday", "lundi"],
        ["tuesday", "mardi"],
        ["wednesday", "mercredi"],
        ["thursday", "jeudi"],
        ["friday", "vendredi"],
        ["saturday", "samedi"],
        ["sunday", "dimanche"],
    ];
    let word = word.to_lowercase();
    match word.as_str() {
        "today" | "aujourd'hui" | "aujourd’hui" => return Some(today),
        "tomorrow" | "demain" => return Some(today.plus(1)),
        "après-demain" | "apres-demain" => return Some(today.plus(2)),
        _ => {}
    }
    if let Some(at) = WEEK.iter().position(|names| names.contains(&word.as_str())) {
        let ahead = (i64::try_from(at).unwrap_or(0) - i64::from(today.weekday())).rem_euclid(7);
        return Some(today.plus(if ahead == 0 { 7 } else { ahead }));
    }
    if let Some(days) = word.strip_prefix('+') {
        let days = days
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| days.parse().ok())??;
        return (1..=3650).contains(&days).then(|| today.plus(days));
    }
    Day::parse_iso(&word)
}

/// Reads a quick entry. A title is always left: a line made only of a day
/// is a title.
#[must_use]
pub fn parse(text: &str, today: Day) -> Quick {
    let mut quick = Quick::default();
    let mut words: Vec<&str> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(found) = word.strip_prefix('!').and_then(priority) {
            quick.priority = Some(found);
        } else if let Some(tag) = word.strip_prefix('#')
            // `#12` is the number of an issue.
            && tag.chars().any(char::is_alphabetic)
        {
            if !quick.tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase()) {
                quick.tags.push(tag.to_string());
            }
        } else if let Some(project) = word.strip_prefix('@')
            && !project.is_empty()
            && quick.project.is_none()
        {
            quick.project = Some(project.to_string());
        } else {
            words.push(word);
        }
    }
    if words.len() > 1
        && let Some(due) = words.last().and_then(|w| day(w, today))
    {
        quick.due = Some(due);
        words.pop();
    }
    quick.title = words.join(" ");
    quick
}

/// The project that `@name` names among `(identifier, title)`: the same
/// title, else the only one that starts so. Spaces are typed `-`.
#[must_use]
pub fn project<'a>(name: &str, projects: &'a [(String, String)]) -> Option<&'a str> {
    let clean = |t: &str| t.trim().to_lowercase().replace(' ', "-");
    let name = clean(name);
    let find = |ok: &dyn Fn(&str) -> bool| {
        let mut found = projects.iter().filter(|(_, title)| ok(&clean(title)));
        let first = found.next()?;
        found.next().is_none().then_some(first.0.as_str())
    };
    find(&|t| t == name).or_else(|| find(&|t| t.starts_with(&name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_gives_a_whole_task() {
        // A Monday.
        let today = Day::parse_iso("2026-12-21").unwrap();
        let q = parse("Écrire la doc !haute #Doc #doc @nexora demain", today);
        assert_eq!(q.title, "Écrire la doc");
        assert_eq!(q.priority, Some(Priority::High));
        assert_eq!(q.tags, ["Doc"]);
        assert_eq!(q.project.as_deref(), Some("nexora"));
        assert_eq!(q.due, Some(today.plus(1)));

        let q = parse("fix #12 for monday's demo !important", today);
        assert_eq!(q.title, "fix #12 for monday's demo !important");
        assert_eq!((q.priority, q.due, q.tags.len()), (None, None, 0));
        assert_eq!(parse("demain", today).title, "demain");
        assert_eq!(parse("  ", today), Quick::default());
        let due = |text: &str| parse(text, today).due.map(Day::iso);
        assert_eq!(due("x monday").as_deref(), Some("2026-12-28"));
        assert_eq!(due("x dimanche").as_deref(), Some("2026-12-27"));
        assert_eq!(due("x +3").as_deref(), Some("2026-12-24"));
        assert_eq!(due("x 2027-02-28").as_deref(), Some("2027-02-28"));
        assert_eq!(due("x 2027-02-30"), None);
        assert_eq!(due("demain x"), None);
    }

    #[test]
    fn a_project_is_found_by_its_name_or_its_only_start() {
        let list = [("1", "NEXORA"), ("2", "Nexora site"), ("3", "Budget")]
            .map(|(id, t)| (id.to_string(), t.to_string()));
        assert_eq!(project("nexora", &list), Some("1"));
        assert_eq!(project("nexora-s", &list), Some("2"));
        assert_eq!(project("bud", &list), Some("3"));
        assert_eq!(project("nex", &list), None, "two of them");
        assert_eq!(project("zzz", &list), None);
    }
}
