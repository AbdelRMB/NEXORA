//! Programs that stay alive and talk through their input and output, such
//! as language servers.

use std::io::{Read, Write};
use std::process::ChildStdin;
use std::sync::{Arc, Mutex, PoisonError};

use nexora_core::{AppError, ErrorCode, pathguard};

use crate::output::{self, Stream};
use crate::{Cmd, Runner, Tree, build_command, confine, file_name, kill_tree};

/// Reads the output of the program until it ends.
pub type Reader = Box<dyn FnOnce(Box<dyn Read + Send>) + Send>;

/// A program running, killed with its children when dropped.
#[derive(Debug)]
pub struct Session {
    stdin: Mutex<Option<ChildStdin>>,
    tree: Arc<Tree>,
}

impl Session {
    /// Writes to the program. May wait for it to read.
    ///
    /// # Errors
    ///
    /// `PROCESS_FAILED` once it ended.
    pub fn write(&self, data: &[u8]) -> Result<(), AppError> {
        let mut stdin = self.stdin.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(pipe) = stdin.as_mut() else {
            return Err(AppError::new(ErrorCode::ProcessFailed));
        };
        pipe.write_all(data)
            .and_then(|()| pipe.flush())
            .map_err(|e| AppError::new(ErrorCode::ProcessFailed).with_cause(e))
    }

    /// Kills the program and its children.
    pub fn kill(&self) {
        kill_tree(&self.tree);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.kill();
    }
}

impl Runner {
    /// Starts a program that is talked to. `read` gets its output in a
    /// thread; the lines of its errors go to [`Cmd::on_line`]. The time
    /// limit, the size limit and the token of `cmd` are not used.
    ///
    /// # Errors
    ///
    /// The errors of [`Runner::look_path`] and `pathguard::clean`,
    /// `PROCESS_FAILED` when it does not start.
    pub fn talk(&self, mut cmd: Cmd, read: Reader) -> Result<Session, AppError> {
        let path = self.look_path(&cmd.program)?;
        let dir = cmd.dir.as_deref().map(pathguard::clean).transpose()?;
        cmd.stdin = Some(Vec::new());
        let failed = |e: Box<dyn std::error::Error + Send + Sync>| {
            AppError::new(ErrorCode::ProcessFailed)
                .param("program", file_name(&path))
                .with_cause(e)
        };
        let mut child = build_command(&cmd, &path, dir.as_deref())
            .spawn()
            .map_err(|e| failed(e.into()))?;
        let tree = match confine(&child) {
            Ok(tree) => Arc::new(tree),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed(e.into()));
            }
        };
        let stdin = Mutex::new(child.stdin.take());
        let errors = child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>);
        let mut lines = cmd.on_line.take();
        std::thread::spawn(move || {
            if let Some(errors) = errors {
                output::follow(errors, |line| {
                    if let Some(handler) = &mut lines {
                        handler(Stream::Stderr, line);
                    }
                });
            }
        });
        let out = child.stdout.take();
        std::thread::spawn(move || {
            if let Some(out) = out {
                read(Box::new(out));
            }
            // Reaped once it ends: nothing else waits for it.
            let _ = child.wait();
        });
        Ok(Session { stdin, tree })
    }
}
