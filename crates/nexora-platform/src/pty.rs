//! A program in a Windows pseudo console (`ConPTY`). The program and all its
//! descendants live in a Job Object: closing the terminal, or NEXORA ending
//! in any way, kills them.
//!
//! `nexora-process` validates the command (absolute program, folder, size)
//! before it reaches [`Pty::spawn`].

use std::ffi::OsString;
use std::path::Path;

use nexora_core::AppError;

/// Largest number of columns or rows of a pseudo terminal.
pub const MAX_SIZE: u16 = 1000;

/// What to start in a pseudo console.
#[derive(Clone, Debug, Default)]
pub struct PtySpec {
    /// Absolute path of the executable.
    pub program: std::path::PathBuf,
    /// Arguments, without the program name.
    pub args: Vec<OsString>,
    /// Absolute working directory.
    pub dir: std::path::PathBuf,
    /// The whole environment of the program.
    pub env: Vec<(OsString, OsString)>,
    /// Initial columns.
    pub cols: u16,
    /// Initial rows.
    pub rows: u16,
}

/// Quotes one argument the way the C runtime of Windows parses it back
/// (`CommandLineToArgvW`): backslashes are doubled only before a quote.
#[must_use]
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// The command line of `program` and `args`.
#[must_use]
pub fn command_line(program: &Path, args: &[OsString]) -> String {
    std::iter::once(program.as_os_str())
        .chain(args.iter().map(OsString::as_os_str))
        .map(|a| quote_arg(&a.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// An environment block (`KEY=VALUE\0…\0\0`, UTF-16), sorted without regard
/// to case as Windows expects.
///
/// # Errors
///
/// `INVALID_ARGUMENT` when a name is empty or holds `=`, or a value a NUL.
pub fn env_block(env: &[(OsString, OsString)]) -> Result<Vec<u16>, AppError> {
    let mut vars: Vec<(String, String)> = Vec::with_capacity(env.len());
    for (k, v) in env {
        let (k, v) = (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned());
        if k.is_empty() || k.chars().skip(1).any(|c| c == '=') || k.contains('\0') || v.contains('\0') {
            return Err(AppError::new(nexora_core::ErrorCode::InvalidArgument).param("field", "env"));
        }
        vars.push((k, v));
    }
    vars.sort_by_key(|(k, _)| k.to_uppercase());
    let mut block = Vec::new();
    for (k, v) in vars {
        block.extend(format!("{k}={v}").encode_utf16());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

pub use imp::Pty;

/// Outside Windows there is no pseudo console: starting fails.
#[cfg(not(windows))]
mod imp {
    use std::fs::File;
    use std::time::Duration;

    use nexora_core::{AppError, ErrorCode};

    use super::PtySpec;

    /// A program running in a pseudo console (never, outside Windows).
    #[derive(Debug)]
    pub struct Pty;

    impl Pty {
        /// Always fails outside Windows.
        ///
        /// # Errors
        ///
        /// `UNSUPPORTED_PLATFORM`.
        pub fn spawn(_: &PtySpec) -> Result<Self, AppError> {
            Err(AppError::new(ErrorCode::UnsupportedPlatform))
        }

        /// Process identifier.
        #[must_use]
        pub fn pid(&self) -> u32 {
            0
        }

        /// The output.
        pub fn take_output(&self) -> Option<File> {
            None
        }

        /// The input.
        pub fn take_input(&self) -> Option<File> {
            None
        }

        /// Changes the size.
        ///
        /// # Errors
        ///
        /// Never.
        pub fn resize(&self, _: u16, _: u16) -> Result<(), AppError> {
            Ok(())
        }

        /// The exit code.
        pub fn wait(&self) -> i32 {
            -1
        }

        /// Whether the program ended.
        #[must_use]
        pub fn ended_within(&self, _: Duration) -> bool {
            true
        }

        /// Closes the console.
        pub fn close_console(&self) {}

        /// Kills the program.
        pub fn kill(&self) {}
    }
}

#[cfg(windows)]
mod imp {
    use std::fs::File;
    use std::os::windows::io::FromRawHandle;
    use std::sync::{Mutex, PoisonError};
    use std::time::Duration;

    use nexora_core::{AppError, ErrorCode};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Console::{
        COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
    };
    use windows::Win32::System::Pipes::CreatePipe;
    use windows::Win32::System::Threading::{
        CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
        EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
        LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION,
        STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
        WaitForSingleObject,
    };
    use windows::core::{PCWSTR, PWSTR};

    use super::{MAX_SIZE, PtySpec, command_line, env_block};
    use crate::procs::Job;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    fn failed(e: windows::core::Error, program: &std::path::Path) -> AppError {
        AppError::new(ErrorCode::ProcessFailed)
            .param(
                "program",
                program
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            )
            .with_cause(AppError::internal(e))
    }

    fn close(handle: HANDLE) {
        if !handle.is_invalid() && !handle.0.is_null() {
            // SAFETY: each handle given here is owned and closed once.
            let _ = unsafe { CloseHandle(handle) };
        }
    }

    /// A program running in a pseudo console.
    #[derive(Debug)]
    pub struct Pty {
        console: Mutex<Option<isize>>,
        process: isize,
        job: Job,
        pid: u32,
        input: Mutex<Option<File>>,
        output: Mutex<Option<File>>,
    }

    // SAFETY: the raw handles are kernel objects usable from any thread;
    // the pseudo console is only used under its mutex.
    unsafe impl Send for Pty {}
    // SAFETY: as above: every use of a handle through `&Pty` is a thread
    // safe kernel call, the console under its mutex.
    unsafe impl Sync for Pty {}

    /// The arguments of a process attached to `console`.
    struct Attributes {
        buffer: Vec<u8>,
    }

    impl Attributes {
        fn new(console: HPCON) -> windows::core::Result<Self> {
            let mut size = 0usize;
            // SAFETY: the first call only reads the size needed; it fails by design.
            let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &raw mut size) };
            let mut buffer = vec![0u8; size];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(buffer.as_mut_ptr().cast());
            // SAFETY: `buffer` has the size asked for and lives as long as `Self`.
            unsafe { InitializeProcThreadAttributeList(Some(list), 1, None, &raw mut size) }?;
            let this = Self { buffer };
            // SAFETY: the value of this attribute is the console handle itself,
            // passed by value as documented, with its size.
            unsafe {
                UpdateProcThreadAttribute(
                    this.list(),
                    0,
                    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                    Some(console.0 as *const std::ffi::c_void),
                    size_of::<HPCON>(),
                    None,
                    None,
                )
            }?;
            Ok(this)
        }

        fn list(&self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
            LPPROC_THREAD_ATTRIBUTE_LIST(self.buffer.as_ptr().cast_mut().cast())
        }
    }

    impl Drop for Attributes {
        fn drop(&mut self) {
            // SAFETY: the list was initialised in `new`.
            unsafe { DeleteProcThreadAttributeList(self.list()) };
        }
    }

    fn coord(cols: u16, rows: u16) -> COORD {
        COORD {
            X: i16::try_from(cols.min(MAX_SIZE)).unwrap_or(80),
            Y: i16::try_from(rows.min(MAX_SIZE)).unwrap_or(24),
        }
    }

    impl Pty {
        /// Starts the program in a new pseudo console.
        ///
        /// # Errors
        ///
        /// `INVALID_ARGUMENT` (environment), `PROCESS_FAILED`.
        pub fn spawn(spec: &PtySpec) -> Result<Self, AppError> {
            let env = env_block(&spec.env)?;
            let (mut in_read, mut in_write) = (HANDLE::default(), HANDLE::default());
            let (mut out_read, mut out_write) = (HANDLE::default(), HANDLE::default());
            // SAFETY: two anonymous pipes, their handles closed below.
            unsafe { CreatePipe(&raw mut in_read, &raw mut in_write, None, 0) }
                .map_err(|e| failed(e, &spec.program))?;
            // SAFETY: as above.
            if let Err(e) = unsafe { CreatePipe(&raw mut out_read, &raw mut out_write, None, 0) } {
                close(in_read);
                close(in_write);
                return Err(failed(e, &spec.program));
            }
            // SAFETY: the pipes are open; the console keeps its own copies.
            let console = unsafe { CreatePseudoConsole(coord(spec.cols, spec.rows), in_read, out_write, 0) };
            close(in_read);
            close(out_write);
            let console = match console {
                Ok(c) => c,
                Err(e) => {
                    close(in_write);
                    close(out_read);
                    return Err(failed(e, &spec.program));
                }
            };
            // SAFETY: the write end of the input and the read end of the output
            // are owned from here on by the files.
            let (input, output) = unsafe {
                (
                    File::from_raw_handle(in_write.0),
                    File::from_raw_handle(out_read.0),
                )
            };
            match Self::start(spec, console, &env) {
                Ok((process, pid, job)) => Ok(Self {
                    console: Mutex::new(Some(console.0)),
                    process: process.0 as isize,
                    job,
                    pid,
                    input: Mutex::new(Some(input)),
                    output: Mutex::new(Some(output)),
                }),
                Err(e) => {
                    // SAFETY: the console was created above and is not used again.
                    unsafe { ClosePseudoConsole(console) };
                    Err(e)
                }
            }
        }

        fn start(spec: &PtySpec, console: HPCON, env: &[u16]) -> Result<(HANDLE, u32, Job), AppError> {
            let program = wide(spec.program.as_os_str());
            let mut line = wide(std::ffi::OsStr::new(&command_line(&spec.program, &spec.args)));
            let dir = wide(spec.dir.as_os_str());
            let attributes = Attributes::new(console).map_err(|e| failed(e, &spec.program))?;
            let mut info = STARTUPINFOEXW::default();
            info.StartupInfo.cb = crate::size32::<STARTUPINFOEXW>();
            // Empty standard handles: the program talks to the pseudo console
            // only, never to handles NEXORA itself may hold.
            info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            info.lpAttributeList = attributes.list();
            let mut process = PROCESS_INFORMATION::default();
            // SAFETY: every buffer is NUL terminated and outlives the call; the
            // environment block is UTF-16 as the flag says; `info` is a
            // STARTUPINFOEXW as EXTENDED_STARTUPINFO_PRESENT says.
            unsafe {
                CreateProcessW(
                    PCWSTR(program.as_ptr()),
                    Some(PWSTR(line.as_mut_ptr())),
                    None,
                    None,
                    false,
                    EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED,
                    Some(env.as_ptr().cast()),
                    PCWSTR(dir.as_ptr()),
                    &raw const info.StartupInfo,
                    &raw mut process,
                )
            }
            .map_err(|e| failed(e, &spec.program))?;
            drop(attributes);
            // Suspended until it is in the job: it cannot start anything
            // outside it.
            let job = Job::kill_on_close()
                .and_then(|job| job.assign_handle_and_resume(process.hProcess).map(|()| job));
            close(process.hThread);
            match job {
                Ok(job) => Ok((process.hProcess, process.dwProcessId, job)),
                Err(e) => {
                    // SAFETY: the process handle is open; it is closed right after.
                    let _ = unsafe { TerminateProcess(process.hProcess, 1) };
                    close(process.hProcess);
                    Err(e)
                }
            }
        }

        /// Process identifier of the program.
        #[must_use]
        pub fn pid(&self) -> u32 {
            self.pid
        }

        /// The output (VT sequences, UTF-8), once.
        pub fn take_output(&self) -> Option<File> {
            self.output.lock().unwrap_or_else(PoisonError::into_inner).take()
        }

        /// The input, once.
        pub fn take_input(&self) -> Option<File> {
            self.input.lock().unwrap_or_else(PoisonError::into_inner).take()
        }

        /// Changes the size of the terminal; nothing once the program ended.
        ///
        /// # Errors
        ///
        /// `PROCESS_FAILED`.
        pub fn resize(&self, cols: u16, rows: u16) -> Result<(), AppError> {
            let console = self.console.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(c) = *console {
                // SAFETY: the console is open while it is in the mutex.
                unsafe { ResizePseudoConsole(HPCON(c), coord(cols, rows)) }
                    .map_err(|e| AppError::new(ErrorCode::ProcessFailed).with_cause(AppError::internal(e)))?;
            }
            Ok(())
        }

        /// Waits for the program to end and returns its exit code. The
        /// pseudo console is then closed so that the output drains.
        pub fn wait(&self) -> i32 {
            let process = HANDLE(self.process as *mut std::ffi::c_void);
            // SAFETY: the process handle stays open until `self` is dropped.
            let _ = unsafe { WaitForSingleObject(process, INFINITE) };
            let mut code = 0u32;
            // SAFETY: as above; `code` is writable.
            let _ = unsafe { GetExitCodeProcess(process, &raw mut code) };
            self.close_console();
            i32::from_ne_bytes(code.to_ne_bytes())
        }

        /// Whether the program has ended, waiting at most `timeout`.
        #[must_use]
        pub fn ended_within(&self, timeout: Duration) -> bool {
            let process = HANDLE(self.process as *mut std::ffi::c_void);
            let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
            // SAFETY: the process handle stays open until `self` is dropped.
            (unsafe { WaitForSingleObject(process, ms) }) == WAIT_OBJECT_0
        }

        /// Closes the pseudo console: the programs attached to it receive
        /// `CTRL_CLOSE_EVENT` and may end cleanly. It may block until the
        /// output is read: call it while the output is still read.
        pub fn close_console(&self) {
            let mut console = self.console.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(c) = console.take() {
                // SAFETY: the console is closed once, taken out of the mutex.
                unsafe { ClosePseudoConsole(HPCON(c)) };
            }
        }

        /// Kills the program and all its descendants.
        pub fn kill(&self) {
            self.job.terminate();
        }
    }

    impl Drop for Pty {
        fn drop(&mut self) {
            self.job.terminate();
            self.close_console();
            close(HANDLE(self.process as *mut std::ffi::c_void));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;

    use super::{command_line, env_block, quote_arg};

    #[test]
    fn arguments_are_quoted_like_the_c_runtime_reads_them() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("two words"), "\"two words\"");
        assert_eq!(quote_arg(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote_arg(r"C:\dir with space\"), r#""C:\dir with space\\""#);
        assert_eq!(quote_arg(r"a\\b"), r"a\\b");
        assert_eq!(
            command_line(
                Path::new(r"C:\Program Files\pwsh.exe"),
                &[OsString::from("-NoLogo")]
            ),
            r#""C:\Program Files\pwsh.exe" -NoLogo"#
        );
    }

    #[test]
    fn the_environment_block_is_sorted_and_ends_twice() {
        let env = [
            ("b".into(), "2".into()),
            ("A".into(), "1".into()),
            ("=C:".into(), r"C:\".into()),
        ];
        let block = env_block(&env).unwrap();
        let text = String::from_utf16(&block).unwrap();
        assert_eq!(text, "=C:=C:\\\0A=1\0b=2\0\0");
        assert!(env_block(&[("".into(), "x".into())]).is_err());
        assert!(env_block(&[("a=b".into(), "x".into())]).is_err());
        assert_eq!(env_block(&[]).unwrap(), [0, 0]);
    }
}
