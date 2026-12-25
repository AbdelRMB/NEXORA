//! The servers known, and where they are on this computer.

use std::path::{Path, PathBuf};

use nexora_core::{AppError, ErrorCode};
use nexora_process::Runner;

/// A server published with npm: started with Node, never through its
/// `.cmd` file, which would go through a shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Npm {
    package: &'static str,
    entry: &'static str,
}

/// A server NEXORA knows how to start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    /// Its program, also its name.
    pub name: &'static str,
    args: &'static [&'static str],
    npm: Option<Npm>,
    /// The extensions of its files, and their language for the protocol.
    languages: &'static [(&'static str, &'static str)],
    /// The command that installs it.
    pub install: &'static str,
}

/// The servers known.
pub const KNOWN: &[Known] = &[
    Known {
        name: "rust-analyzer",
        args: &[],
        npm: None,
        languages: &[("rs", "rust")],
        install: "rustup component add rust-analyzer",
    },
    Known {
        name: "typescript-language-server",
        args: &["--stdio"],
        npm: Some(Npm {
            package: "typescript-language-server",
            entry: "lib/cli.mjs",
        }),
        languages: &[
            ("ts", "typescript"),
            ("mts", "typescript"),
            ("cts", "typescript"),
            ("tsx", "typescriptreact"),
            ("js", "javascript"),
            ("mjs", "javascript"),
            ("cjs", "javascript"),
            ("jsx", "javascriptreact"),
        ],
        install: "npm install -g typescript-language-server typescript",
    },
    Known {
        name: "pyright-langserver",
        args: &["--stdio"],
        npm: Some(Npm {
            package: "pyright",
            entry: "langserver.index.js",
        }),
        languages: &[("py", "python"), ("pyi", "python")],
        install: "npm install -g pyright",
    },
    Known {
        name: "gopls",
        args: &[],
        npm: None,
        languages: &[("go", "go")],
        install: "go install golang.org/x/tools/gopls@latest",
    },
    Known {
        name: "clangd",
        args: &[],
        npm: None,
        languages: &[
            ("c", "c"),
            ("h", "c"),
            ("cc", "cpp"),
            ("cpp", "cpp"),
            ("cxx", "cpp"),
            ("hh", "cpp"),
            ("hpp", "cpp"),
            ("hxx", "cpp"),
        ],
        install: "winget install LLVM.clangd",
    },
    Known {
        name: "csharp-ls",
        args: &[],
        npm: None,
        languages: &[("cs", "csharp")],
        install: "dotnet tool install --global csharp-ls",
    },
];

/// A server the user chose, before the known ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Custom {
    /// The extensions of its files.
    pub extensions: Vec<String>,
    /// The absolute path of its program, or a name of the `PATH`.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
}

/// The server of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Server {
    Known(&'static Known),
    Custom(Custom),
}

/// A program and its arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Start {
    pub program: PathBuf,
    pub args: Vec<String>,
}

fn extension(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())
}

impl Server {
    /// The server of the file `path`, and its language.
    pub(crate) fn of(path: &str, custom: &[Custom]) -> Option<(Self, String)> {
        let extension = extension(path)?;
        let known = KNOWN.iter().find_map(|k| {
            let (_, language) = k.languages.iter().find(|(e, _)| *e == extension)?;
            Some((k, (*language).to_string()))
        });
        if let Some(chosen) = custom
            .iter()
            .find(|c| c.extensions.iter().any(|e| e.eq_ignore_ascii_case(&extension)))
        {
            let language = known.map_or(extension, |(_, language)| language);
            return Some((Self::Custom(chosen.clone()), language));
        }
        known.map(|(k, language)| (Self::Known(k), language))
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Self::Known(k) => k.name.to_string(),
            Self::Custom(c) => Path::new(&c.program)
                .file_stem()
                .map_or_else(|| c.program.clone(), |n| n.to_string_lossy().into_owned()),
        }
    }

    pub(crate) const fn install(&self) -> &'static str {
        match self {
            Self::Known(k) => k.install,
            Self::Custom(_) => "",
        }
    }

    /// How to start it, for the project in `root`. A known server is never
    /// taken from the project itself.
    pub(crate) fn find(&self, runner: &Runner, root: &Path) -> Result<Start, AppError> {
        match self {
            Self::Custom(c) => Ok(Start {
                program: runner.look_path(&c.program)?,
                args: c.args.clone(),
            }),
            Self::Known(k) => {
                let start = k.find(runner, &std::env::var_os("PATH").unwrap_or_default())?;
                let from_project = |path: &Path| crate::uri::inside(root, path).is_some();
                if from_project(&start.program) || start.args.iter().any(|a| from_project(Path::new(a))) {
                    return Err(AppError::new(ErrorCode::ProcessNotFound).param("program", k.name));
                }
                Ok(start)
            }
        }
    }
}

impl Known {
    fn find(&self, runner: &Runner, path: &std::ffi::OsStr) -> Result<Start, AppError> {
        let args = self.args.iter().map(ToString::to_string);
        let missing = match runner.look_path(self.name) {
            Ok(program) => {
                return Ok(Start {
                    program,
                    args: args.collect(),
                });
            }
            Err(e) => e,
        };
        let Some(npm) = self.npm else { return Err(missing) };
        let script = std::env::split_paths(path)
            .filter(|dir| dir.is_absolute() && dir.join(format!("{}.cmd", self.name)).is_file())
            .map(|dir| dir.join("node_modules").join(npm.package).join(npm.entry))
            .find(|script| script.is_file())
            .ok_or(missing)?;
        Ok(Start {
            program: runner.look_path("node")?,
            args: std::iter::once(script.to_string_lossy().into_owned())
                .chain(args)
                .collect(),
        })
    }
}

/// The server of `path` among the known ones.
#[must_use]
pub fn known_for(path: &str) -> Option<&'static Known> {
    match Server::of(path, &[])? {
        (Server::Known(k), _) => Some(k),
        (Server::Custom(_), _) => None,
    }
}

/// Where the program of a known server is, on this computer.
#[must_use]
pub fn installed(runner: &Runner, server: &Known) -> Option<PathBuf> {
    let start = server
        .find(runner, &std::env::var_os("PATH").unwrap_or_default())
        .ok()?;
    Some(match server.npm {
        Some(_) if start.args.len() > server.args.len() => PathBuf::from(&start.args[0]),
        _ => start.program,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_has_its_server() {
        let of = |path: &str| Server::of(path, &[]).map(|(s, language)| (s.name(), language));
        assert_eq!(of("src/main.RS"), Some(("rust-analyzer".into(), "rust".into())));
        assert_eq!(
            of("a.d/x.tsx"),
            Some(("typescript-language-server".into(), "typescriptreact".into()))
        );
        assert_eq!(of("a.rs/README"), None);
        assert_eq!(of("notes.txt"), None);
        let mine = [Custom {
            extensions: vec!["rs".into(), "lua".into()],
            program: r"C:\tools\mine.exe".into(),
            args: Vec::new(),
        }];
        let (server, language) = Server::of("x.rs", &mine).unwrap();
        assert_eq!((server.name().as_str(), language.as_str()), ("mine", "rust"));
        assert_eq!(Server::of("x.lua", &mine).unwrap().1, "lua");
    }

    #[cfg(windows)]
    #[test]
    fn a_server_of_npm_is_started_without_its_batch_file() {
        let dir = tempfile::tempdir().unwrap();
        let server = Known {
            name: "nexora-test-server",
            args: &["--stdio"],
            npm: Some(Npm {
                package: "test-server",
                entry: "cli.js",
            }),
            languages: &[],
            install: "",
        };
        let path = std::env::join_paths([dir.path()]).unwrap();
        let runner = Runner::new();
        assert!(server.find(&runner, &path).is_err());
        std::fs::write(dir.path().join("nexora-test-server.cmd"), "").unwrap();
        let package = dir.path().join("node_modules").join("test-server");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("cli.js"), "").unwrap();
        // Node may be missing on the computer of the tests.
        if let Ok(start) = server.find(&runner, &path) {
            assert!(start.program.ends_with("node.exe"));
            assert_eq!(start.args, [package.join("cli.js").to_str().unwrap(), "--stdio"]);
        }
    }
}
