//! The workflows of a repository: turning them on or off, starting one with
//! its inputs (`workflow_dispatch`), and cancelling a run.
//!
//! The inputs are read from the workflow file. Only the part of YAML these
//! files use for them is understood: nested blocks, plain or quoted values,
//! lists on one or several lines, texts on several lines.

use std::collections::BTreeMap;
use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use serde::Deserialize;

use crate::client::{Client, Priority, TTL_LIST};
use crate::pulls::{bad, valid_branch};
use crate::repos::repo_path;
use crate::wire;

/// A workflow file is changed while it is tried.
const TTL_FILE: Duration = Duration::from_secs(30);
/// Largest workflow file read.
const MAX_FILE: usize = 512 * 1024;
/// GitHub accepts no more inputs.
const MAX_INPUTS: usize = 25;
/// Longest value sent for an input.
const MAX_VALUE: usize = 65_535;

/// A workflow of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Workflow {
    /// Identifier.
    pub id: u64,
    /// Name.
    #[serde(default)]
    pub name: String,
    /// Its file (`.github/workflows/ci.yml`).
    #[serde(default)]
    pub path: String,
    /// `active`, `disabled_manually`, `disabled_inactivity`…
    #[serde(default)]
    pub state: String,
}

impl Workflow {
    /// Whether it runs.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.state == "active"
    }

    /// Whether its file is one of the repository: GitHub also lists its own
    /// (`dynamic/…`), which cannot be started.
    #[must_use]
    pub fn has_file(&self) -> bool {
        self.path.starts_with(".github/workflows/")
    }
}

/// What an input accepts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum InputKind {
    /// Any text (also the name of an environment).
    #[default]
    Text,
    /// A number.
    Number,
    /// `true` or `false`.
    Boolean,
    /// One of these values.
    Choice(Vec<String>),
}

/// An input of a workflow started by hand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkflowInput {
    /// Its key.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// Whether a value is needed.
    pub required: bool,
    /// Its value when none is given.
    pub default: String,
    /// What it accepts.
    pub kind: InputKind,
}

impl WorkflowInput {
    /// Whether `value` can be sent.
    #[must_use]
    pub fn accepts(&self, value: &str) -> bool {
        if value.trim().is_empty() {
            return !self.required;
        }
        value.len() <= MAX_VALUE
            && match &self.kind {
                InputKind::Text => true,
                InputKind::Number => value.trim().parse::<f64>().is_ok_and(f64::is_finite),
                InputKind::Boolean => matches!(value, "true" | "false"),
                InputKind::Choice(options) => options.iter().any(|o| o == value),
            }
    }
}

/// A line of YAML: its indentation and its text, without comment.
#[derive(Clone, Copy)]
pub(crate) struct Line<'a> {
    /// From 1.
    pub number: usize,
    pub indent: usize,
    pub text: &'a str,
}

/// A key of a block, its value on the same line, and the deeper lines
/// below it.
pub(crate) struct Block<'a, 'b> {
    pub key: String,
    pub value: &'a str,
    pub line: usize,
    pub below: &'b [Line<'a>],
}

/// `text` up to a comment (` #…`), quotes respected.
pub(crate) fn without_comment(text: &str) -> &str {
    let mut quote = None;
    let mut before = ' ';
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') if matches!(before, ' ' | '[' | ',' | ':') => quote = Some(c),
            (None, '#') if before == ' ' => return text[..i].trim_end(),
            _ => {}
        }
        before = c;
    }
    text.trim_end()
}

pub(crate) fn scalar(text: &str) -> String {
    let text = text.trim();
    if let Some(inner) = text.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
        return inner.replace("''", "'");
    }
    if let Some(inner) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        return inner.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    match text {
        "~" | "null" => String::new(),
        _ => text.to_string(),
    }
}

/// `key: value`, the key without quotes.
pub(crate) fn pair(text: &str) -> Option<(String, &str)> {
    let first = text.chars().next()?;
    let (key, value) = if matches!(first, '"' | '\'') {
        let end = text[1..].find(first)? + 1;
        (&text[1..end], text[end + 1..].trim_start().strip_prefix(':')?)
    } else {
        let at = text
            .match_indices(':')
            .find(|(i, _)| matches!(text.as_bytes().get(i + 1), None | Some(b' ')))?
            .0;
        (&text[..at], &text[at + 1..])
    };
    Some((key.trim().to_string(), value.trim()))
}

/// The key, the value and the lines below of each entry of [`blocks`].
fn entries<'a, 'b>(lines: &'b [Line<'a>]) -> Vec<(String, &'a str, &'b [Line<'a>])> {
    let all = blocks(lines).into_iter();
    all.map(|b| (b.key, b.value, b.below)).collect()
}

/// The entries of the block at the start of `lines`.
pub(crate) fn blocks<'a, 'b>(lines: &'b [Line<'a>]) -> Vec<Block<'a, 'b>> {
    let Some(indent) = lines.first().map(|l| l.indent) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() && lines[i].indent >= indent {
        let start = i + 1;
        let mut end = start;
        // A list may be at the level of its key.
        while end < lines.len()
            && (lines[end].indent > indent
                || (lines[end].indent == indent && lines[end].text.starts_with('-')))
        {
            end += 1;
        }
        if let Some((key, value)) = pair(lines[i].text) {
            out.push(Block {
                key,
                value,
                line: lines[i].number,
                below: &lines[start..end],
            });
        }
        i = end;
    }
    out
}

/// A value that may go on below (`|`, `>` or nothing on its line).
fn long_text(value: &str, below: &[Line<'_>]) -> String {
    let folded = value.starts_with(['|', '>']);
    if !folded && !value.is_empty() && below.is_empty() {
        return scalar(value);
    }
    let first = (!folded && !value.is_empty()).then_some(value);
    let text: Vec<&str> = first.into_iter().chain(below.iter().map(|l| l.text)).collect();
    scalar(&text.join(" "))
}

/// The items of `[a, b]`, or of `- a` lines.
pub(crate) fn list(value: &str, below: &[Line<'_>]) -> Vec<String> {
    if let Some(inner) = value.strip_prefix('[') {
        let mut whole = inner.to_string();
        for l in below {
            whole.push(' ');
            whole.push_str(l.text);
        }
        let inner = whole.trim_end().trim_end_matches(']');
        return inner.split(',').map(scalar).filter(|v| !v.is_empty()).collect();
    }
    below
        .iter()
        .filter_map(|l| l.text.strip_prefix('-'))
        .map(scalar)
        .collect()
}

/// The inputs a workflow file declares for a start by hand; `None` when it
/// cannot be started so.
#[must_use]
pub fn dispatch_inputs(yaml: &str) -> Option<Vec<WorkflowInput>> {
    let lines: Vec<Line<'_>> = yaml
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .map(|(i, l)| {
            let text = l.trim_start_matches(' ');
            Line {
                number: i + 1,
                indent: l.len() - text.len(),
                text: without_comment(text),
            }
        })
        .filter(|l| !l.text.is_empty() && l.text != "---")
        .collect();
    let top = entries(&lines);
    let (_, value, below) = top.iter().find(|(k, _, _)| k == "on")?;
    if !value.is_empty() || below.first().is_some_and(|l| l.text.starts_with('-')) {
        // `on: workflow_dispatch`, `on: [push, workflow_dispatch]`.
        let events = if value.is_empty() || value.starts_with('[') {
            list(value, below)
        } else {
            vec![scalar(value)]
        };
        return events.iter().any(|e| e == "workflow_dispatch").then(Vec::new);
    }
    let events = entries(below);
    let (_, _, dispatch) = events.iter().find(|(k, _, _)| k == "workflow_dispatch")?;
    let inputs = entries(dispatch)
        .into_iter()
        .find(|(k, _, _)| k == "inputs")
        .map_or(&[][..], |(_, _, below)| below);
    Some(
        entries(inputs)
            .into_iter()
            .take(MAX_INPUTS)
            .map(|(name, _, below)| input(name, below))
            .collect(),
    )
}

fn input(name: String, below: &[Line<'_>]) -> WorkflowInput {
    let mut out = WorkflowInput {
        name,
        ..WorkflowInput::default()
    };
    let mut kind = String::new();
    let mut options = Vec::new();
    for (key, value, below) in entries(below) {
        match key.as_str() {
            "description" => out.description = long_text(value, below),
            "default" => out.default = long_text(value, below),
            "required" => out.required = scalar(value) == "true",
            "type" => kind = scalar(value),
            "options" => options = list(value, below),
            _ => {}
        }
    }
    out.kind = match kind.as_str() {
        "boolean" => InputKind::Boolean,
        "number" => InputKind::Number,
        "choice" if !options.is_empty() => InputKind::Choice(options),
        _ => InputKind::Text,
    };
    // GitHub starts with the first choice, and with a box not checked.
    if out.default.is_empty() {
        match &out.kind {
            InputKind::Choice(options) => out.default = options.first().cloned().unwrap_or_default(),
            InputKind::Boolean => out.default = "false".into(),
            _ => {}
        }
    }
    out
}

#[derive(Deserialize)]
struct Workflows {
    #[serde(default)]
    workflows: Vec<Workflow>,
}

#[derive(Deserialize)]
struct Content {
    #[serde(default)]
    content: String,
    #[serde(default)]
    encoding: String,
}

#[derive(Deserialize)]
struct BranchName {
    name: String,
}

fn workflow_path(owner: &str, name: &str, workflow: u64) -> Result<String, AppError> {
    if workflow == 0 {
        return Err(bad("workflow"));
    }
    Ok(format!(
        "{}/actions/workflows/{workflow}",
        repo_path(owner, name)?
    ))
}

impl Client {
    /// The workflows of a repository (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn workflows(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        force: bool,
    ) -> Result<Vec<Workflow>, AppError> {
        let path = format!("{}/actions/workflows?per_page=100", repo_path(owner, name)?);
        let (list, _): (Workflows, _) = self.get(p, &path, TTL_LIST, force)?;
        Ok(list.workflows)
    }

    /// The names of the branches of a repository (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn branches(&self, p: Priority, owner: &str, name: &str) -> Result<Vec<String>, AppError> {
        let path = format!("{}/branches?per_page=100", repo_path(owner, name)?);
        let (list, _): (Vec<BranchName>, _) = self.get(p, &path, TTL_LIST, false)?;
        Ok(list.into_iter().map(|b| b.name).collect())
    }

    /// The inputs of a workflow, as its file on `branch` declares them;
    /// `None` when it cannot be started by hand from there.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_NOT_FOUND` (no such file on the branch),
    /// `GITHUB_*`.
    pub fn workflow_inputs(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        workflow: &Workflow,
        branch: &str,
    ) -> Result<Option<Vec<WorkflowInput>>, AppError> {
        if !workflow.has_file() || workflow.path.contains("..") {
            return Err(bad("workflow"));
        }
        if !valid_branch(branch) {
            return Err(bad("branch"));
        }
        let file: Vec<String> = workflow.path.split('/').map(wire::path_segment).collect();
        let path = format!(
            "{}/contents/{}?ref={}",
            repo_path(owner, name)?,
            file.join("/"),
            wire::form_value(branch)
        );
        let (file, _): (Content, _) = self.get(p, &path, TTL_FILE, false)?;
        let text = (file.encoding == "base64")
            .then(|| wire::base64(&file.content))
            .flatten()
            .filter(|b| b.len() <= MAX_FILE)
            .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))?;
        Ok(dispatch_inputs(&String::from_utf8_lossy(&text)))
    }

    /// Starts a workflow on a branch, with the values of its inputs.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_FORBIDDEN`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn dispatch(
        &self,
        owner: &str,
        name: &str,
        workflow: u64,
        branch: &str,
        inputs: &BTreeMap<String, String>,
    ) -> Result<(), AppError> {
        let path = format!("{}/dispatches", workflow_path(owner, name, workflow)?);
        if !valid_branch(branch) {
            return Err(bad("branch"));
        }
        if inputs.len() > MAX_INPUTS || inputs.values().any(|v| v.len() > MAX_VALUE) {
            return Err(bad("inputs"));
        }
        let body = serde_json::json!({"ref": branch, "inputs": inputs});
        self.write::<serde_json::Value>("POST", &path, Some(&body))
            .map(drop)
    }

    /// Turns a workflow on or off.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_FORBIDDEN`, `GITHUB_*`.
    pub fn enable_workflow(&self, owner: &str, name: &str, workflow: u64, on: bool) -> Result<(), AppError> {
        let what = if on { "enable" } else { "disable" };
        let path = format!("{}/{what}", workflow_path(owner, name, workflow)?);
        self.write::<serde_json::Value>("PUT", &path, None).map(drop)
    }

    /// Cancels a run that has not ended.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_FORBIDDEN`, `GITHUB_VALIDATION` (it has
    /// just ended), `GITHUB_*`.
    pub fn cancel_run(&self, owner: &str, name: &str, run: u64) -> Result<(), AppError> {
        if run == 0 {
            return Err(bad("run"));
        }
        let path = format!("{}/actions/runs/{run}/cancel", repo_path(owner, name)?);
        self.write::<serde_json::Value>("POST", &path, None).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflows_not_started_by_hand_say_so() {
        assert_eq!(dispatch_inputs("name: CI\non: push\njobs: {}\n"), None);
        assert_eq!(dispatch_inputs("on: [push, pull_request]\n"), None);
        assert_eq!(dispatch_inputs("on:\n  push:\n    branches: [main]\n"), None);
        // Only the events count, not a job of that name.
        assert_eq!(dispatch_inputs("on: push\njobs:\n  workflow_dispatch:\n"), None);
        assert_eq!(dispatch_inputs(""), None);
    }

    #[test]
    fn every_way_to_write_the_event_is_read() {
        for yaml in [
            "on: workflow_dispatch",
            "\"on\": [push, 'workflow_dispatch'] # by hand",
            "on:\n  - push\n  - workflow_dispatch\njobs:\n",
            "on:\n- workflow_dispatch\n",
            "on:\r\n  workflow_dispatch:\r\n  push:\r\n",
            "on:\n  push:\n  workflow_dispatch: {}\n",
        ] {
            assert_eq!(dispatch_inputs(yaml), Some(Vec::new()), "{yaml}");
        }
    }

    #[test]
    fn inputs_are_read_with_their_type() {
        let yaml = r#"
name: Release
on:
  push:
    tags: ["v*"]
  workflow_dispatch:
    inputs:
      # The version.
      version:
        description: 'Version, e.g. "1.2" # not a comment'
        required: true
      level:
        description: >
          How much
          is logged
        type: choice
        default: info
        options:
          - debug
          - info
      channel:
        type: choice
        options: [beta, "stable"]
      dry-run:
        type: boolean
        default: true
      count: { type: number }
      retries:
        type: number
        default: 3   # times
jobs:
  build:
    runs-on: windows-latest
"#;
        let inputs = dispatch_inputs(yaml).unwrap();
        let names: Vec<&str> = inputs.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            ["version", "level", "channel", "dry-run", "count", "retries"]
        );
        assert_eq!(inputs[0].description, "Version, e.g. \"1.2\" # not a comment");
        assert!(inputs[0].required && !inputs[0].accepts(" ") && inputs[0].accepts("1.2"));
        assert_eq!(inputs[1].description, "How much is logged");
        assert_eq!(
            inputs[1].kind,
            InputKind::Choice(vec!["debug".into(), "info".into()])
        );
        assert_eq!(inputs[1].default, "info");
        assert!(!inputs[1].accepts("trace"));
        assert_eq!(inputs[2].default, "beta");
        assert_eq!(
            (inputs[3].kind.clone(), inputs[3].default.as_str()),
            (InputKind::Boolean, "true")
        );
        assert_eq!(
            (inputs[5].kind.clone(), inputs[5].default.as_str()),
            (InputKind::Number, "3")
        );
        assert!(!inputs[5].accepts("many") && inputs[5].accepts("-2.5"));
    }
}
