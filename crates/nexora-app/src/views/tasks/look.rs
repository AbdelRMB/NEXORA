//! How a status, a priority and a last day look: the same in every view of
//! the tasks.

use gpui::{App, Hsla};
use nexora_i18n::{Msg, msg};
use nexora_tasks::{Day, Frequency, Priority, Rule, Status, Task};
use nexora_ui::i18n::{Format, t};
use nexora_ui::theme::Theme;
use nexora_widgets::IconName;
use nexora_widgets::select::SelectOption;

/// The icon and colour of a status.
pub(crate) fn status(status: Status, theme: &Theme) -> (IconName, Hsla) {
    let p = &theme.palette;
    match status {
        Status::Backlog => (IconName::Circle, p.text_faint.into()),
        Status::Todo => (IconName::Circle, p.text.into()),
        Status::InProgress => (IconName::CircleDot, p.warning.into()),
        Status::Review => (IconName::Eye, theme.accent_text().into()),
        Status::Done => (IconName::CircleCheck, p.success.into()),
    }
}

/// The name of a status.
pub(crate) fn status_label(status: Status) -> Msg {
    Msg::dynamic(nexora_i18n::msg_prefix!("tasks-status-"), status.as_str())
}

/// The colour of a priority.
pub(crate) fn priority_color(priority: Priority, theme: &Theme) -> Hsla {
    let p = &theme.palette;
    match priority {
        Priority::None => p.text_faint.into(),
        Priority::Low => p.text_muted.into(),
        Priority::Medium => theme.accent_text().into(),
        Priority::High => p.warning.into(),
        Priority::Urgent => p.danger.into(),
    }
}

/// The name of a priority.
pub(crate) fn priority_label(priority: Priority) -> Msg {
    Msg::dynamic(nexora_i18n::msg_prefix!("tasks-priority-"), priority.as_str())
}

/// A day, said the shortest way: "tomorrow", `Dec 24`, `Jan 4, 2028`.
pub(crate) fn day_label(day: Day, today: Day, cx: &App) -> String {
    let format = Format::of(cx);
    match day.0 - today.0 {
        -1 => t(&msg!("tasks-day-yesterday"), cx).to_string(),
        0 => t(&msg!("tasks-day-today"), cx).to_string(),
        1 => t(&msg!("tasks-day-tomorrow"), cx).to_string(),
        2..=6 | -6..=-2 => format!("{} {}", format.weekday(day.0), format.day_month(day.0)),
        _ if day.ymd().0 == today.ymd().0 => format.day_month(day.0),
        _ => format.day(day.0),
    }
}

/// The colour of the last day of a task.
pub(crate) fn due_color(task: &Task, today: Day, theme: &Theme) -> Hsla {
    let p = &theme.palette;
    match task.due {
        _ if task.is_done() => p.text_faint.into(),
        Some(due) if due < today => p.danger.into(),
        Some(due) if due == today => p.warning.into(),
        _ => p.text_muted.into(),
    }
}

/// The statuses, for a select.
pub(crate) fn status_options() -> Vec<SelectOption> {
    Status::ALL
        .into_iter()
        .map(|s| SelectOption::new(s.as_str(), status_label(s)))
        .collect()
}

/// The priorities, for a select.
pub(crate) fn priority_options() -> Vec<SelectOption> {
    Priority::ALL
        .into_iter()
        .map(|p| SelectOption::new(p.as_str(), priority_label(p)))
        .collect()
}

/// The recurrences offered, by code. A rule that is none of them is
/// `custom`.
pub(crate) const REPEATS: [&str; 8] = [
    "never",
    "daily",
    "weekdays",
    "weekly",
    "biweekly",
    "monthly",
    "quarterly",
    "yearly",
];

/// Monday to Friday.
const WORK_DAYS: u8 = 0b001_1111;

/// The name of a recurrence offered.
pub(crate) fn repeat_label(code: &str) -> Msg {
    Msg::dynamic(nexora_i18n::msg_prefix!("tasks-repeat-"), code)
}

/// The code of a recurrence.
pub(crate) fn repeat_code(rule: Option<&Rule>) -> &'static str {
    let Some(rule) = rule else {
        return "never";
    };
    match (rule.frequency, rule.interval) {
        (Frequency::Daily, 1) => "daily",
        (Frequency::Weekly, 1) if rule.weekdays == WORK_DAYS => "weekdays",
        (Frequency::Weekly, 1) if rule.weekdays.count_ones() <= 1 => "weekly",
        (Frequency::Weekly, 2) if rule.weekdays.count_ones() <= 1 => "biweekly",
        (Frequency::Monthly, 1) => "monthly",
        (Frequency::Monthly, 3) => "quarterly",
        (Frequency::Monthly, 12) => "yearly",
        _ => "custom",
    }
}

/// The recurrence of a code, ending on `until`.
pub(crate) fn repeat_rule(code: &str, until: Option<Day>) -> Option<Rule> {
    let (frequency, interval, weekdays) = match code {
        "daily" => (Frequency::Daily, 1, 0),
        "weekdays" => (Frequency::Weekly, 1, WORK_DAYS),
        "weekly" => (Frequency::Weekly, 1, 0),
        "biweekly" => (Frequency::Weekly, 2, 0),
        "monthly" => (Frequency::Monthly, 1, 0),
        "quarterly" => (Frequency::Monthly, 3, 0),
        "yearly" => (Frequency::Monthly, 12, 0),
        _ => return None,
    };
    Some(Rule {
        frequency,
        interval,
        weekdays,
        month_day: 0,
        until,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_recurrence_offered_reads_back() {
        let day = Day::parse_iso("2026-12-21").unwrap();
        for code in REPEATS {
            let rule = repeat_rule(code, None).map(|r| r.anchored(day));
            assert_eq!(repeat_code(rule.as_ref()), code);
        }
        let other = Rule::parse("FREQ=DAILY;INTERVAL=3").unwrap();
        assert_eq!(repeat_code(Some(&other)), "custom");
    }
}
