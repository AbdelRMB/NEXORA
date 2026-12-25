//! Running processes: Job Objects that kill a whole process tree, the list
//! of descendants of a process, and whether a process is alive.

use std::collections::{HashMap, HashSet, VecDeque};

use nexora_core::AppError;

/// A running process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcInfo {
    /// Process identifier.
    pub pid: u32,
    /// Identifier of the parent process.
    pub parent: u32,
    /// Executable name, as the system reports it.
    pub name: String,
}

/// Console hosts a pseudo terminal starts next to the shell: not programs
/// the user runs.
const HOST_PROCESSES: &[&str] = &["conhost.exe", "openconsole.exe"];

/// The processes started, directly or not, by `pid`, without the console
/// hosts, in breadth-first order.
///
/// # Errors
///
/// `INTERNAL` if the processes cannot be listed.
pub fn descendants(pid: u32) -> Result<Vec<ProcInfo>, AppError> {
    Ok(descendants_in(&snapshot()?, pid))
}

/// The processes of `all` started, directly or not, by `pid`, as in
/// [`descendants`].
#[must_use]
pub fn descendants_in(all: &[ProcInfo], pid: u32) -> Vec<ProcInfo> {
    if pid == 0 {
        return Vec::new();
    }
    let mut children: HashMap<u32, Vec<&ProcInfo>> = HashMap::new();
    for p in all.iter().filter(|p| p.pid != p.parent) {
        children.entry(p.parent).or_default().push(p);
    }
    let mut out = Vec::new();
    let mut seen = HashSet::from([pid]);
    let mut queue = VecDeque::from([pid]);
    while let Some(next) = queue.pop_front() {
        for child in children.get(&next).into_iter().flatten() {
            if !seen.insert(child.pid) {
                continue;
            }
            if !HOST_PROCESSES.contains(&child.name.to_ascii_lowercase().as_str()) {
                out.push((*child).clone());
            }
            queue.push_back(child.pid);
        }
    }
    out
}

/// Every process.
///
/// # Errors
///
/// `INTERNAL` if the processes cannot be listed.
pub fn all() -> Result<Vec<ProcInfo>, AppError> {
    snapshot()
}

/// What a process uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measure {
    /// Process identifier.
    pub pid: u32,
    /// Processor time since its start.
    pub cpu: std::time::Duration,
    /// Memory of its own, in bytes.
    pub memory: u64,
}

/// What each of `pids` uses; those that ended or cannot be read are left
/// out.
#[must_use]
pub fn measure(pids: &[u32]) -> Vec<Measure> {
    pids.iter().filter_map(|pid| measure_one(*pid)).collect()
}

#[cfg(windows)]
fn measure_one(pid: u32) -> Option<Measure> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: opening a process to read its counters only; checked here.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let (mut start, mut end) = (FILETIME::default(), FILETIME::default());
    let (mut kernel, mut user) = (FILETIME::default(), FILETIME::default());
    // SAFETY: `handle` is open and the four structures outlive the call.
    let times = unsafe {
        GetProcessTimes(
            handle,
            &raw mut start,
            &raw mut end,
            &raw mut kernel,
            &raw mut user,
        )
    };
    let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = crate::size32::<PROCESS_MEMORY_COUNTERS_EX>();
    // SAFETY: `memory` is the extended structure and `size` its exact size,
    // which tells the system what to fill.
    let counted =
        unsafe { GetProcessMemoryInfo(handle, (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>(), size) };
    // SAFETY: closed exactly once.
    let _ = unsafe { CloseHandle(handle) };
    times.ok()?;
    counted.ok()?;
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Some(Measure {
        pid,
        // In units of 100 nanoseconds.
        cpu: std::time::Duration::from_nanos((ticks(kernel) + ticks(user)).saturating_mul(100)),
        memory: u64::try_from(memory.PrivateUsage).unwrap_or(0),
    })
}

#[cfg(not(windows))]
fn measure_one(_: u32) -> Option<Measure> {
    None
}

#[cfg(windows)]
fn snapshot() -> Result<Vec<ProcInfo>, AppError> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    // SAFETY: a snapshot of the processes; the handle is closed below.
    let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(AppError::internal)?;
    let mut entry = PROCESSENTRY32W {
        dwSize: crate::size32::<PROCESSENTRY32W>(),
        ..Default::default()
    };
    let mut out = Vec::new();
    // SAFETY: `handle` is a valid snapshot and `entry` a writable structure
    // whose size field is set, as Process32FirstW requires.
    let mut more = unsafe { Process32FirstW(handle, &raw mut entry) }.is_ok();
    while more {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        out.push(ProcInfo {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: String::from_utf16_lossy(&entry.szExeFile[..len]),
        });
        // SAFETY: as for Process32FirstW.
        more = unsafe { Process32NextW(handle, &raw mut entry) }.is_ok();
    }
    // SAFETY: the snapshot handle is closed exactly once.
    let _ = unsafe { CloseHandle(handle) };
    Ok(out)
}

#[cfg(not(windows))]
fn snapshot() -> Result<Vec<ProcInfo>, AppError> {
    Ok(Vec::new())
}

/// What tells a process from another one that takes its identifier later:
/// when it started, in units of 100 nanoseconds.
#[must_use]
pub fn started(pid: u32) -> Option<u64> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
        let process = Opened::new(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        process.started()
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

/// The command line of a process; `None` when it ended or belongs to
/// someone else. It may hold secrets: to be compared, never kept nor shown.
#[must_use]
pub fn command_line(pid: u32) -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
        Opened::new(pid, PROCESS_QUERY_LIMITED_INFORMATION)?.command_line()
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

/// Ends the process `pid` that started at `start` ([`started`]), at once.
///
/// # Errors
///
/// `NOT_FOUND` (it ended), `PERMISSION_DENIED` (Windows refuses: it belongs to
/// the system or to someone else).
#[cfg(windows)]
pub fn stop(pid: u32, start: u64) -> Result<(), AppError> {
    use nexora_core::ErrorCode;
    use windows::Win32::System::Threading::{
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
    };
    if started(pid) != Some(start) {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    let denied = || AppError::new(ErrorCode::PermissionDenied);
    let process =
        Opened::new(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE).ok_or_else(denied)?;
    // Another one took the identifier since: the handle cannot change.
    if process.started() != Some(start) {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    // SAFETY: the handle is open with the right to end the process.
    unsafe { TerminateProcess(process.0, 1) }.map_err(|e| denied().with_cause(e))
}

/// A process opened, closed once dropped.
#[cfg(windows)]
struct Opened(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Opened {
    fn new(pid: u32, access: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS) -> Option<Self> {
        use windows::Win32::System::Threading::OpenProcess;
        // SAFETY: the handle is checked here, and closed by `drop`.
        unsafe { OpenProcess(access, false, pid) }.ok().map(Self)
    }

    fn started(&self) -> Option<u64> {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::GetProcessTimes;
        let mut times = [FILETIME::default(); 4];
        let [start, end, kernel, user] = &mut times;
        // SAFETY: the handle is open and the four structures outlive the call.
        unsafe {
            GetProcessTimes(
                self.0,
                &raw mut *start,
                &raw mut *end,
                &raw mut *kernel,
                &raw mut *user,
            )
        }
        .ok()?;
        Some((u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime))
    }

    fn command_line(&self) -> Option<String> {
        use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
        use windows::Win32::Foundation::UNICODE_STRING;
        // A command line has at most 32,767 characters, after its header.
        // Of `u64`, for the alignment of the header.
        let mut buffer = vec![0_u64; (size_of::<UNICODE_STRING>() + 2 * 32_768).div_ceil(8)];
        let bytes = u32::try_from(buffer.len() * 8).ok()?;
        let mut used = 0_u32;
        // SAFETY: `buffer` is writable, holds `bytes` bytes and outlives the
        // call; `used` too.
        let status = unsafe {
            NtQueryInformationProcess(
                self.0,
                ProcessCommandLineInformation,
                buffer.as_mut_ptr().cast(),
                bytes,
                &raw mut used,
            )
        };
        if status.is_err() {
            return None;
        }
        // SAFETY: the call filled the header at the start of `buffer`, which
        // is large enough and aligned for it.
        let text = unsafe { buffer.as_ptr().cast::<UNICODE_STRING>().read() };
        let units = usize::from(text.Length) / 2;
        let from = buffer.as_ptr() as usize;
        let at = text.Buffer.0 as usize;
        // The text is inside the buffer, or it is not read.
        if at < from || at + units * 2 > from + buffer.len() * 8 || !at.is_multiple_of(2) {
            return None;
        }
        // SAFETY: checked above: `units` aligned 16-bit values of `buffer`,
        // which is alive and no longer written.
        let units = unsafe { std::slice::from_raw_parts(text.Buffer.0, units) };
        Some(String::from_utf16_lossy(units))
    }
}

#[cfg(windows)]
impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: opened by `new`, closed exactly once.
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// Whether the process `pid` is still running.
#[cfg(windows)]
#[must_use]
pub fn is_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // SAFETY: opening a process for synchronisation only; checked below.
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return false;
    };
    // SAFETY: `handle` is open; a zero timeout only reads the state.
    let running = unsafe { WaitForSingleObject(handle, 0) } == WAIT_TIMEOUT;
    // SAFETY: closed exactly once.
    let _ = unsafe { CloseHandle(handle) };
    running
}

/// A Job Object whose processes are all killed when it is dropped or
/// terminated, including when NEXORA itself crashes (the system closes it).
#[cfg(windows)]
#[derive(Debug)]
pub struct Job {
    handle: windows::Win32::Foundation::HANDLE,
}

// SAFETY: a job handle is a kernel object usable from any thread.
#[cfg(windows)]
unsafe impl Send for Job {}
// SAFETY: the calls made through `&Job` are thread safe kernel calls.
#[cfg(windows)]
unsafe impl Sync for Job {}

#[cfg(windows)]
#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtResumeProcess(process: windows::Win32::Foundation::HANDLE) -> i32;
}

#[cfg(windows)]
impl Job {
    /// A new job, killing its processes when its last handle is closed.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if the job cannot be created.
    pub fn kill_on_close() -> Result<Self, AppError> {
        use windows::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        // SAFETY: an anonymous job with default security.
        let handle = unsafe { CreateJobObjectW(None, None) }.map_err(AppError::internal)?;
        let job = Self { handle };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` is the documented structure for this class and the
        // size passed is its exact size.
        unsafe {
            SetInformationJobObject(
                job.handle,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                crate::size32::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(),
            )
        }
        .map_err(AppError::internal)?;
        Ok(job)
    }

    /// Puts `child`, started suspended, in the job, then lets it run: it
    /// cannot start any process outside the job.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if the process cannot be assigned or resumed.
    pub fn assign_and_resume(&self, child: &std::process::Child) -> Result<(), AppError> {
        use std::os::windows::io::AsRawHandle;
        self.assign_handle_and_resume(windows::Win32::Foundation::HANDLE(child.as_raw_handle()))
    }

    /// Puts the process `process`, started suspended, in the job, then lets
    /// it run. `process` must be an open process handle.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if the process cannot be assigned or resumed.
    pub fn assign_handle_and_resume(
        &self,
        process: windows::Win32::Foundation::HANDLE,
    ) -> Result<(), AppError> {
        use windows::Win32::System::JobObjects::AssignProcessToJobObject;
        // SAFETY: `process` is an open process handle, alive for the call;
        // `self.handle` is an open job.
        unsafe { AssignProcessToJobObject(self.handle, process) }.map_err(AppError::internal)?;
        // SAFETY: as above; resumes the threads of the suspended process.
        let status = unsafe { NtResumeProcess(process) };
        if status == 0 {
            Ok(())
        } else {
            Err(AppError::internal(format!("resume failed: NTSTATUS {status:#x}")))
        }
    }

    /// Kills every process of the job.
    pub fn terminate(&self) {
        use windows::Win32::System::JobObjects::TerminateJobObject;
        // SAFETY: `self.handle` is an open job.
        let _ = unsafe { TerminateJobObject(self.handle, 1) };
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        // SAFETY: the job handle is closed exactly once: its processes die.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, name: &str) -> ProcInfo {
        ProcInfo {
            pid,
            parent,
            name: name.to_string(),
        }
    }

    #[test]
    fn descendants_skip_console_hosts_and_loops() {
        let all = [
            p(10, 1, "pwsh.exe"),
            p(11, 10, "conhost.exe"),
            p(12, 10, "node.exe"),
            p(13, 12, "esbuild.exe"),
            p(14, 13, "OpenConsole.exe"),
            p(20, 20, "self-parent.exe"),
            p(30, 99, "other.exe"),
        ];
        let names: Vec<_> = descendants_in(&all, 10).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["node.exe", "esbuild.exe"]);
        assert_eq!(descendants_in(&all, 0), Vec::<ProcInfo>::new());
    }

    #[cfg(windows)]
    #[test]
    fn a_process_is_stopped_but_never_the_next_one_with_its_identifier() {
        use nexora_core::ErrorCode;
        let mut child = std::process::Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let start = started(pid).unwrap();
        assert!(command_line(pid).unwrap().contains("-n"));
        assert_eq!(stop(pid, start + 1).unwrap_err().code(), ErrorCode::NotFound);
        assert!(is_alive(pid));
        stop(pid, start).unwrap();
        assert!(!child.wait().unwrap().success());
        assert_eq!(command_line(0), None);
    }

    #[cfg(windows)]
    #[test]
    fn the_current_process_is_measured() {
        let found = measure(&[std::process::id(), 0]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].memory > 100_000);
    }

    #[test]
    fn the_current_process_is_alive_and_listed() {
        let me = std::process::id();
        assert!(is_alive(me));
        assert!(snapshot().unwrap().iter().any(|p| p.pid == me));
        assert!(!is_alive(u32::MAX - 3));
    }
}
