//! A first look at a workflow file: the mistakes GitHub would answer with
//! after the push. Only what is certainly wrong is told; expressions and
//! the inputs of the actions are left to GitHub.

use crate::workflows::{Line, blocks, list, pair, scalar, without_comment};

/// The events GitHub starts a workflow on.
const EVENTS: &[&str] = &[
    "branch_protection_rule",
    "check_run",
    "check_suite",
    "create",
    "delete",
    "deployment",
    "deployment_status",
    "discussion",
    "discussion_comment",
    "fork",
    "gollum",
    "image_version",
    "issue_comment",
    "issues",
    "label",
    "merge_group",
    "milestone",
    "page_build",
    "project",
    "project_card",
    "project_column",
    "public",
    "pull_request",
    "pull_request_comment",
    "pull_request_review",
    "pull_request_review_comment",
    "pull_request_target",
    "push",
    "registry_package",
    "release",
    "repository_dispatch",
    "schedule",
    "status",
    "watch",
    "workflow_call",
    "workflow_dispatch",
    "workflow_run",
];

/// What is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fault {
    /// A tab in the indentation: YAML wants spaces.
    Tab,
    /// Nothing starts the workflow.
    NoTrigger,
    /// An event GitHub does not know.
    UnknownEvent,
    /// No job.
    NoJobs,
    /// A job does not say where it runs.
    NoRunner,
    /// A job has no step.
    NoSteps,
    /// A job waits for one that is not there.
    UnknownNeed,
    /// A step neither runs a command nor uses an action.
    EmptyStep,
    /// A step does both.
    DoubleStep,
    /// A key written twice.
    Duplicate,
    /// `${{` never closed.
    OpenExpression,
}

/// A mistake of a workflow file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowProblem {
    /// Its line, from 1.
    pub line: usize,
    /// What is wrong.
    pub fault: Fault,
    /// The job, the event or the key it is about.
    pub name: String,
}

/// Whether `path` is the file of a workflow.
#[must_use]
pub fn is_workflow_file(path: &str) -> bool {
    path.strip_prefix(".github/workflows/")
        .filter(|name| !name.contains('/'))
        .and_then(|name| name.rsplit_once('.'))
        .is_some_and(|(_, extension)| matches!(extension, "yml" | "yaml"))
}

/// Whether what follows, deeper, is a text written on several lines.
fn opens_text(text: &str) -> bool {
    let mut value = text;
    while let Some(rest) = value.strip_prefix("- ") {
        value = rest.trim_start();
    }
    if let Some((_, after)) = pair(value) {
        value = after;
    }
    let mut chars = value.chars();
    matches!(chars.next(), Some('|' | '>')) && chars.all(|c| matches!(c, '+' | '-' | '1'..='9'))
}

/// The lines of the file, the texts on several lines left out.
fn read<'a>(yaml: &'a str, found: &mut Vec<WorkflowProblem>) -> Vec<Line<'a>> {
    let mut out: Vec<Line<'a>> = Vec::new();
    // The indentation of the key whose text is being skipped.
    let mut skipping: Option<usize> = None;
    for (i, raw) in yaml.trim_start_matches('\u{feff}').lines().enumerate() {
        let blank = raw.len() - raw.trim_start().len();
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        let text = without_comment(raw.trim_start());
        if raw.trim().is_empty() || skipping.is_some_and(|at| indent > at) {
            continue;
        }
        skipping = None;
        if text.is_empty() || text == "---" {
            continue;
        }
        if raw[..blank].contains('\t') {
            found.push(problem(i + 1, Fault::Tab, ""));
            continue;
        }
        if opens_text(text) {
            skipping = Some(indent);
        }
        out.push(Line {
            number: i + 1,
            indent,
            text,
        });
    }
    out
}

fn problem(line: usize, fault: Fault, name: &str) -> WorkflowProblem {
    WorkflowProblem {
        line,
        fault,
        name: name.to_string(),
    }
}

/// The items of a list, each with the lines of its own: `- a: 1` is the
/// line `a: 1`, as deep as what follows it.
fn items<'a>(lines: &[Line<'a>]) -> Vec<Vec<Line<'a>>> {
    let Some(indent) = lines.first().map(|l| l.indent) else {
        return Vec::new();
    };
    let mut out: Vec<Vec<Line<'a>>> = Vec::new();
    for l in lines {
        let dash = l.text.strip_prefix('-').filter(|_| l.indent == indent);
        if let Some(rest) = dash.filter(|r| r.is_empty() || r.starts_with(' ')) {
            let text = rest.trim_start();
            out.push(Vec::new());
            if let (Some(item), false) = (out.last_mut(), text.is_empty()) {
                item.push(Line {
                    number: l.number,
                    indent: indent + l.text.len() - text.len(),
                    text,
                });
            }
        } else if let Some(item) = out.last_mut() {
            item.push(*l);
        }
    }
    out
}

/// The keys written twice in a block.
fn duplicates(lines: &[Line<'_>], found: &mut Vec<WorkflowProblem>) {
    let mut seen = Vec::new();
    for b in blocks(lines) {
        if seen.contains(&b.key) && b.key != "<<" {
            found.push(problem(b.line, Fault::Duplicate, &b.key));
        }
        seen.push(b.key);
    }
}

/// What starts the workflow.
fn triggers(top: &[crate::workflows::Block<'_, '_>], found: &mut Vec<WorkflowProblem>) {
    let Some(on) = top.iter().find(|b| b.key == "on") else {
        found.push(problem(1, Fault::NoTrigger, ""));
        return;
    };
    let below_is_list = on.below.first().is_some_and(|l| l.text.starts_with('-'));
    let events: Vec<(usize, String)> = if on.value.starts_with('[') || below_is_list {
        list(on.value, on.below)
            .into_iter()
            .map(|e| {
                let at = on.below.iter().find(|l| l.text.contains(e.as_str()));
                (at.map_or(on.line, |l| l.number), e)
            })
            .collect()
    } else if on.value.is_empty() {
        blocks(on.below).into_iter().map(|b| (b.line, b.key)).collect()
    } else if on.value.starts_with(['{', '*', '&']) {
        return;
    } else {
        vec![(on.line, scalar(on.value))]
    };
    if events.is_empty() {
        found.push(problem(on.line, Fault::NoTrigger, ""));
    }
    for (line, event) in events {
        if !EVENTS.contains(&event.as_str()) {
            found.push(problem(line, Fault::UnknownEvent, &event));
        }
    }
}

fn steps(lines: &[Line<'_>], found: &mut Vec<WorkflowProblem>) {
    for item in items(lines) {
        let Some(first) = item.first() else { continue };
        if first.text.starts_with(['{', '*', '&']) {
            continue;
        }
        let keys = blocks(&item);
        let has = |key: &str| keys.iter().any(|k| k.key == key);
        match (has("run"), has("uses")) {
            _ if has("<<") => {}
            (false, false) => found.push(problem(first.number, Fault::EmptyStep, "")),
            (true, true) => found.push(problem(first.number, Fault::DoubleStep, "")),
            _ => {}
        }
        duplicates(&item, found);
    }
}

fn jobs(top: &[crate::workflows::Block<'_, '_>], found: &mut Vec<WorkflowProblem>) {
    let Some(all) = top.iter().find(|b| b.key == "jobs") else {
        found.push(problem(1, Fault::NoJobs, ""));
        return;
    };
    if !all.value.is_empty() {
        return;
    }
    let list_of = blocks(all.below);
    if list_of.is_empty() {
        found.push(problem(all.line, Fault::NoJobs, ""));
    }
    duplicates(all.below, found);
    for job in &list_of {
        if !job.value.is_empty() {
            continue;
        }
        let keys = blocks(job.below);
        let key = |name: &str| keys.iter().find(|k| k.key == name);
        // A job that calls another workflow, or that takes from an anchor.
        if key("uses").is_none() && key("<<").is_none() {
            if key("runs-on").is_none() {
                found.push(problem(job.line, Fault::NoRunner, &job.key));
            }
            match key("steps") {
                None => found.push(problem(job.line, Fault::NoSteps, &job.key)),
                Some(s) if s.value.is_empty() && s.below.is_empty() => {
                    found.push(problem(s.line, Fault::NoSteps, &job.key));
                }
                Some(s) if s.value.is_empty() => steps(s.below, found),
                Some(_) => {}
            }
        }
        if let Some(needs) = key("needs") {
            let names = if needs.value.is_empty() || needs.value.starts_with('[') {
                list(needs.value, needs.below)
            } else {
                vec![scalar(needs.value)]
            };
            for name in names {
                if !list_of.iter().any(|j| j.key == name) {
                    found.push(problem(needs.line, Fault::UnknownNeed, &name));
                }
            }
        }
        duplicates(job.below, found);
    }
}

/// The mistakes of a workflow file, in the order of its lines; none for an
/// empty one.
#[must_use]
pub fn workflow_problems(yaml: &str) -> Vec<WorkflowProblem> {
    let mut found = Vec::new();
    let lines = read(yaml, &mut found);
    if lines.is_empty() {
        return found;
    }
    // With tabs, what is inside what cannot be told.
    if found.is_empty() {
        let top = blocks(&lines);
        duplicates(&lines, &mut found);
        triggers(&top, &mut found);
        jobs(&top, &mut found);
    }
    for (i, l) in lines.iter().enumerate() {
        let open = l.text.rfind("${{").is_some_and(|at| !l.text[at..].contains("}}"));
        // It may go on below.
        let goes_on = lines.get(i + 1).is_some_and(|n| n.indent > l.indent);
        if open && !goes_on {
            found.push(problem(l.number, Fault::OpenExpression, ""));
        }
    }
    found.sort_by_key(|p| p.line);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faults(yaml: &str) -> Vec<(usize, Fault, String)> {
        let found = workflow_problems(yaml);
        found.into_iter().map(|p| (p.line, p.fault, p.name)).collect()
    }

    #[test]
    fn a_good_workflow_has_no_problem() {
        let yaml = r#"# CI
name: CI
"on":
  push:
    branches: [main]
  workflow_dispatch:
env:
  A: "${{ github.ref }}"
jobs:
  build:
    runs-on: windows-latest
    steps:
    - uses: actions/checkout@v4
    - name: Test
      if: >-
        ${{ github.ref ==
        'x' }}
      run: |
        jobs:
        	echo "a tab # here" ${{
        run: twice
        run: twice

    -   name: Last # a comment
        run: cargo test
  call:
    needs: [build]
    uses: ./.github/workflows/other.yml
  after:
    needs:
      - build
      - call
    runs-on: ${{ matrix.os }}
    steps:
      - run: echo done
"#;
        assert_eq!(faults(yaml), []);
        assert_eq!(faults(""), []);
        assert_eq!(
            faults("on: [push, pull_request]\njobs:\n  a:\n    uses: ./x\n"),
            []
        );
    }

    #[test]
    fn the_mistakes_are_told_with_their_line() {
        let yaml = "on:\n  pushes:\njobs:\n  a:\n    steps:\n      - name: nothing\n      - run: x\n        uses: y\n        run: z\n  b:\n    needs: c\n    runs-on: x\n    env:\n      A: ${{ secrets.A }\n";
        assert_eq!(
            faults(yaml),
            [
                (2, Fault::UnknownEvent, "pushes".into()),
                (4, Fault::NoRunner, "a".into()),
                (6, Fault::EmptyStep, String::new()),
                (7, Fault::DoubleStep, String::new()),
                (9, Fault::Duplicate, "run".into()),
                (10, Fault::NoSteps, "b".into()),
                (11, Fault::UnknownNeed, "c".into()),
                (14, Fault::OpenExpression, String::new()),
            ]
        );
        assert_eq!(
            faults("name: x\n"),
            [
                (1, Fault::NoTrigger, String::new()),
                (1, Fault::NoJobs, String::new())
            ]
        );
        assert_eq!(
            faults("on: push\njobs:\n\ta:\n"),
            [(3, Fault::Tab, String::new())]
        );
    }

    #[test]
    fn only_the_files_of_workflows_are_read() {
        assert!(is_workflow_file(".github/workflows/ci.yml"));
        for other in ["ci.yml", ".github/workflows/a/ci.yml", ".github/workflows/x.md"] {
            assert!(!is_workflow_file(other), "{other}");
        }
    }
}
