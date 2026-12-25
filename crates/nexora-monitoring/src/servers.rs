//! The local servers: the programs that listen to a port of this computer,
//! and the project each one was started for.

use std::collections::HashMap;

use nexora_core::AppError;
use nexora_platform::ports::{self, Listener};
use nexora_platform::procs::{self, ProcInfo};

/// Programs developers run servers with, without `.exe`.
const TOOLS: &[&str] = &[
    "air",
    "beam.smp",
    "bun",
    "caddy",
    "cargo",
    "com.docker.backend",
    "deno",
    "dotnet",
    "erl",
    "esbuild",
    "go",
    "httpd",
    "hugo",
    "iisexpress",
    "java",
    "javaw",
    "memcached",
    "minio",
    "mongod",
    "mysqld",
    "nginx",
    "node",
    "php",
    "php-cgi",
    "postgres",
    "py",
    "python",
    "pythonw",
    "redis-server",
    "ruby",
    "uvicorn",
    "valkey-server",
    "wslrelay",
];
/// How many parents of a server are looked at.
const ANCESTORS: usize = 8;

/// A folder a server may belong to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The project.
    pub project: String,
    /// Its folder.
    pub path: String,
}

/// A terminal of the application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    /// Its process.
    pub pid: u32,
    /// Its name.
    pub name: String,
    /// The folder it is in.
    pub folder: String,
}

/// A program that listens to a port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    /// The port.
    pub port: u16,
    /// The process.
    pub pid: u32,
    /// When it started, to stop this one and no other; `None` when Windows
    /// does not say: it cannot be stopped from here.
    pub started: Option<u64>,
    /// The program, without `.exe`.
    pub program: String,
    /// Only this computer reaches it.
    pub local: bool,
    /// The project it was started for.
    pub project: Option<String>,
    /// The terminal of the application it runs in.
    pub terminal: Option<String>,
    /// Of a project, of a terminal, or run by a developer's tool.
    pub development: bool,
}

/// `text` as paths are compared: lower case, with `\`.
fn flat(text: &str) -> String {
    text.replace('/', "\\").to_lowercase()
}

/// The deepest place whose folder is named in `text`, already [`flat`].
fn place_in<'a>(places: &'a [(String, &'a Place)], text: &str) -> Option<&'a Place> {
    let named = |path: &str| {
        text.match_indices(path).any(|(at, _)| {
            // `C:\api` is not in `C:\api-old`.
            let next = text[at + path.len()..].chars().next();
            next.is_none_or(|c| matches!(c, '\\' | '"' | '\'' | ' ' | ';' | ','))
        })
    };
    let found = places.iter().filter(|(path, _)| named(path));
    found.max_by_key(|(path, _)| path.len()).map(|(_, place)| *place)
}

/// The servers among `listeners`; `line` gives the command line of a process.
fn servers(
    listeners: &[Listener],
    all: &[ProcInfo],
    places: &[Place],
    shells: &[Shell],
    mut line: impl FnMut(u32) -> Option<String>,
) -> Vec<Server> {
    let by_pid: HashMap<u32, &ProcInfo> = all.iter().map(|p| (p.pid, p)).collect();
    let places: Vec<(String, &Place)> = places
        .iter()
        .map(|p| (flat(p.path.trim_end_matches(['\\', '/'])), p))
        .filter(|(path, _)| !path.is_empty())
        .collect();
    let mut lines: HashMap<u32, Option<String>> = HashMap::new();
    let mut out: Vec<Server> = Vec::new();
    for l in listeners {
        // The kernel and what has no process.
        if l.pid <= 4 {
            continue;
        }
        let Some(process) = by_pid.get(&l.pid) else {
            continue;
        };
        let lower = process.name.to_lowercase();
        let program = process.name[..lower.strip_suffix(".exe").unwrap_or(&lower).len()].to_string();
        let (mut project, mut terminal) = (None, None);
        let mut next = Some(*process);
        for _ in 0..ANCESTORS {
            let Some(p) = next else { break };
            if let Some(shell) = shells.iter().find(|s| s.pid == p.pid) {
                terminal = Some(shell.name.clone());
                project = project.or_else(|| place_in(&places, &flat(&shell.folder)));
                break;
            }
            if project.is_none() {
                let text = lines
                    .entry(p.pid)
                    .or_insert_with(|| line(p.pid).map(|t| flat(&t)));
                project = text.as_deref().and_then(|t| place_in(&places, t));
            }
            next = by_pid.get(&p.parent).copied().filter(|n| n.pid != p.pid);
        }
        let known = TOOLS.contains(&program.to_lowercase().as_str()) || is_python(&program);
        out.push(Server {
            port: l.port,
            pid: l.pid,
            started: None,
            local: l.local,
            development: known || project.is_some() || terminal.is_some(),
            project: project.map(|p| p.project.clone()),
            program,
            terminal,
        });
    }
    out
}

/// `python3`, `python3.13`…
fn is_python(program: &str) -> bool {
    program
        .to_lowercase()
        .strip_prefix("python")
        .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

/// Every server of this computer but `app` itself, by port.
///
/// # Errors
///
/// `INTERNAL` if the ports or the processes cannot be listed.
pub fn find(app: u32, places: &[Place], shells: &[Shell]) -> Result<Vec<Server>, AppError> {
    let mut listeners = ports::listeners()?;
    listeners.retain(|l| l.pid != app);
    let mut found = servers(&listeners, &procs::all()?, places, shells, procs::command_line);
    for server in &mut found {
        server.started = procs::started(server.pid);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, parent: u32, name: &str) -> ProcInfo {
        ProcInfo {
            pid,
            parent,
            name: name.into(),
        }
    }

    fn listener(port: u16, pid: u32) -> Listener {
        Listener {
            port,
            pid,
            local: true,
        }
    }

    #[test]
    fn a_server_belongs_to_the_project_of_its_command_line_or_terminal() {
        let place = |project: &str, path: &str| Place {
            project: project.into(),
            path: path.into(),
        };
        let places = [
            place("api", r"C:\dev\api"),
            place("web", r"C:\dev\api\web\"),
            place("old", r"C:\dev\api-old"),
        ];
        let shells = [Shell {
            pid: 50,
            name: "PowerShell".into(),
            folder: r"C:\Dev\API\src".into(),
        }];
        let all = [
            proc(4, 0, "System"),
            proc(10, 1, "node.exe"),
            proc(11, 12, "vite-server.exe"),
            proc(12, 1, "cmd.exe"),
            proc(20, 50, "python3.13.exe"),
            proc(50, 1, "pwsh.exe"),
            proc(30, 1, "spoolsv.exe"),
        ];
        let listeners = [
            listener(445, 4),
            listener(3000, 10),
            listener(5173, 11),
            listener(8000, 20),
            listener(9000, 30),
            listener(9100, 99),
        ];
        let line = |pid| {
            let text = match pid {
                10 => r#""node" "c:/dev/api/web/server.js""#,
                12 => r"cmd /c C:\dev\api-old\run.cmd",
                _ => return None,
            };
            Some(text.to_string())
        };
        let found = servers(&listeners, &all, &places, &shells, line);
        let brief: Vec<_> = found
            .iter()
            .map(|s| {
                let of = |t: &Option<String>| t.clone().unwrap_or_default();
                (
                    s.port,
                    s.program.as_str(),
                    of(&s.project),
                    of(&s.terminal),
                    s.development,
                )
            })
            .collect();
        assert_eq!(
            brief,
            [
                (3000, "node", "web".to_string(), String::new(), true),
                (5173, "vite-server", "old".into(), String::new(), true),
                (8000, "python3.13", "api".into(), "PowerShell".into(), true),
                (9000, "spoolsv", String::new(), String::new(), false),
            ]
        );
    }
}
