//! The `kubectl` of the user: the few commands that read.

use std::sync::Arc;
use std::time::Duration;

use nexora_core::{AppError, ErrorCode, terminal_text};
use nexora_process::{Cmd, Output, RunError, Runner};

use crate::pod::{self, Pod};

/// Longest wait: a helper may ask the user to sign in.
const PATIENCE: Duration = Duration::from_secs(60);
/// Most lines of logs.
const MAX_LINES: u32 = 2_000;
/// Longest message of `kubectl` shown.
const MAX_MESSAGE: usize = 300;

/// The contexts of the user.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contexts {
    /// Their names.
    pub names: Vec<String>,
    /// The one `kubectl` uses.
    pub current: Option<String>,
}

/// The pods of a context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pods {
    /// Those that fail first.
    pub list: Vec<Pod>,
    /// The user may only see those of the namespace of the context.
    pub one_namespace: bool,
}

/// The `kubectl` of the user.
#[derive(Clone, Debug)]
pub struct Kubectl {
    runner: Arc<Runner>,
    program: String,
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

/// A name of Kubernetes, safe as the value of an option.
fn checked<'a>(name: &'a str, field: &str) -> Result<&'a str, AppError> {
    let ok = !name.is_empty() && name.len() <= 253 && !name.chars().any(char::is_control);
    ok.then_some(name).ok_or_else(|| invalid(field))
}

/// A name of a pod, given alone: never an option.
fn plain(name: &str) -> Result<&str, AppError> {
    let ok = checked(name, "pod")?
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.'))
        && !name.starts_with('-');
    ok.then_some(name).ok_or_else(|| invalid("pod"))
}

/// What `kubectl` complained about.
fn failed(e: RunError) -> AppError {
    let code = e.error.code();
    if code == ErrorCode::ProcessNotFound {
        return AppError::new(ErrorCode::KubernetesMissing);
    }
    if code == ErrorCode::ProcessTimeout {
        return AppError::new(ErrorCode::KubernetesUnavailable);
    }
    let Some(output) = e.output else { return e.error };
    explained(&output.stderr_text())
}

fn explained(stderr: &str) -> AppError {
    let text = terminal_text::plain(stderr);
    let lower = text.to_lowercase();
    let says = |parts: &[&str]| parts.iter().any(|p| lower.contains(p));
    if says(&[
        "forbidden",
        "unauthorized",
        "you must be logged in",
        "getting credentials",
    ]) {
        return AppError::new(ErrorCode::KubernetesForbidden);
    }
    let away = [
        "unable to connect",
        "connection refused",
        "was refused",
        "no such host",
        "i/o timeout",
        "timed out",
        "deadline exceeded",
        "tls handshake",
    ];
    if says(&away) {
        return AppError::new(ErrorCode::KubernetesUnavailable);
    }
    // The last line is the error itself; warnings come before.
    let last = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();
    let message: String = last.trim().chars().take(MAX_MESSAGE).collect();
    AppError::new(ErrorCode::KubernetesRefused).param("message", message)
}

impl Kubectl {
    /// `program`: `kubectl`, searched in the `PATH`, or a full path.
    #[must_use]
    pub fn new(runner: Arc<Runner>, program: impl Into<String>) -> Self {
        Self {
            runner,
            program: program.into(),
        }
    }

    fn run(&self, args: &[String]) -> Result<Output, AppError> {
        // Installed since the last look: found without a restart.
        self.runner.reset_cache();
        let command = Cmd::new(&self.program)
            .args(args)
            .timeout(PATIENCE)
            .category("kubernetes");
        self.runner.run(command).map_err(failed)
    }

    /// The contexts of the configuration of the user. No cluster is
    /// contacted.
    ///
    /// # Errors
    ///
    /// `KUBERNETES_MISSING`, `KUBERNETES_REFUSED` (`message`).
    pub fn contexts(&self) -> Result<Contexts, AppError> {
        let words = |words: &[&str]| words.iter().map(ToString::to_string).collect::<Vec<_>>();
        let output = self.run(&words(&["config", "get-contexts", "--output=name"]))?;
        let names: Vec<String> = output
            .stdout_text()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToString::to_string)
            .collect();
        // Fails when there is none.
        let current = self
            .run(&words(&["config", "current-context"]))
            .ok()
            .map(|o| o.stdout_text().trim().to_string())
            .filter(|c| names.contains(c));
        Ok(Contexts { names, current })
    }

    /// The pods of every namespace, or of that of the context when the user
    /// may not see the others.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`context`), `KUBERNETES_MISSING`,
    /// `KUBERNETES_UNAVAILABLE`, `KUBERNETES_FORBIDDEN`,
    /// `KUBERNETES_REFUSED` (`message`).
    pub fn pods(&self, context: &str) -> Result<Pods, AppError> {
        let read = |everywhere: bool| -> Result<Vec<Pod>, AppError> {
            let mut args = vec![
                "get".to_string(),
                "pods".to_string(),
                format!("--context={}", checked(context, "context")?),
                "--request-timeout=20s".to_string(),
                "--no-headers".to_string(),
                format!("--output={}", pod::COLUMNS),
            ];
            if everywhere {
                args.push("--all-namespaces".to_string());
            }
            Ok(pod::read(&self.run(&args)?.stdout_text()))
        };
        match read(true) {
            Err(e) if e.code() == ErrorCode::KubernetesForbidden => Ok(Pods {
                list: read(false)?,
                one_namespace: true,
            }),
            other => Ok(Pods {
                list: other?,
                one_namespace: false,
            }),
        }
    }

    /// The last lines of the logs of a pod, all its containers together;
    /// `previous`: of its run before the last restart.
    ///
    /// # Errors
    ///
    /// Those of [`Kubectl::pods`].
    pub fn logs(&self, context: &str, pod: &Pod, previous: bool) -> Result<String, AppError> {
        let mut args = vec![
            "logs".to_string(),
            format!("--context={}", checked(context, "context")?),
            format!("--namespace={}", checked(&pod.namespace, "namespace")?),
            "--request-timeout=20s".to_string(),
            format!("--tail={MAX_LINES}"),
            "--all-containers=true".to_string(),
            // A container that has not started says so among the others.
            "--ignore-errors=true".to_string(),
        ];
        if pod.containers.len() > 1 {
            args.push("--prefix=true".to_string());
        }
        if previous {
            args.push("--previous=true".to_string());
        }
        args.push("--".to_string());
        args.push(plain(&pod.name)?.to_string());
        Ok(terminal_text::plain(&self.run(&args)?.stdout_text()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_kubectl_says_is_told_apart() {
        for (stderr, code) in [
            (
                "Unable to connect to the server: dial tcp 10.0.0.1:443: i/o timeout",
                ErrorCode::KubernetesUnavailable,
            ),
            (
                "The connection to the server localhost:8080 was refused - did you specify the right host or port?",
                ErrorCode::KubernetesUnavailable,
            ),
            (
                "Error from server (Forbidden): pods is forbidden: User \"a\" cannot list resource",
                ErrorCode::KubernetesForbidden,
            ),
            (
                "error: You must be logged in to the server (Unauthorized)",
                ErrorCode::KubernetesForbidden,
            ),
            (
                "error: context \"x\" does not exist",
                ErrorCode::KubernetesRefused,
            ),
        ] {
            assert_eq!(explained(stderr).code(), code, "{stderr}");
        }
        let e = explained("Warning: old\nerror: \u{1b}[31mbad\u{1b}[0m\n");
        assert_eq!(e.params()["message"], "error: bad");
    }

    #[test]
    fn a_name_is_never_an_option() {
        assert!(plain("web-1.shop").is_ok());
        for name in ["", "-f", "--kubeconfig=x", "a b", "a/b", "A", "a\n"] {
            assert!(plain(name).is_err(), "{name:?}");
        }
        assert!(checked("arn:aws:eks:eu-west-3:1:cluster/shop", "context").is_ok());
        assert!(checked("a\nb", "context").is_err());
    }

    #[test]
    fn without_kubectl_it_is_said() {
        let absent = std::env::temp_dir().join("nexora-no-kubectl").join("kubectl.exe");
        let kubectl = Kubectl::new(Arc::default(), absent.to_string_lossy());
        assert_eq!(
            kubectl.contexts().unwrap_err().code(),
            ErrorCode::KubernetesMissing
        );
    }
}
