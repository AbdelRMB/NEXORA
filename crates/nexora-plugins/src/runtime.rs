//! Runs the code of an extension, alone: it sees its own memory and four
//! functions, nothing of the computer.
//!
//! Every event gets a fresh instance, thrown away afterwards: nothing leaks
//! from one run to the next, and a run stopped half way leaves nothing
//! behind. The guest copies the messages in its memory itself, so the
//! application never calls back into it while it waits for an answer.

use std::time::{Duration, Instant};

use nexora_core::{AppError, ErrorCode};
use wasmi::{
    Caller, Config, EnforcedLimits, Engine, Error, Extern, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, TrapCode,
};

/// Largest memory of an extension.
pub const MAX_MEMORY: usize = 64 * 1024 * 1024;
/// Largest message between an extension and the application.
pub const MAX_MESSAGE: usize = 2 * 1024 * 1024;
/// Work allowed for one event: about a second of computation.
const FUEL: u64 = 1_000_000_000;
/// Work counted for a call, on top of the size of its messages.
const CALL_FUEL: u64 = 100_000;
/// Calls allowed for one event.
const MAX_CALLS: u32 = 200;
/// Past this, the calls are refused: the extension has to finish.
const DEADLINE: Duration = Duration::from_secs(30);
/// Longest line an extension writes in the log.
const MAX_LOG: usize = 500;

/// Name under which the functions are imported.
const NAMESPACE: &str = "nexora";
/// The function called for each event.
const ENTRY: &str = "nexora_run";

/// What answers the calls of an extension. The permissions are checked
/// there.
pub trait Host: Send {
    /// Answers `message`, in JSON.
    fn call(&mut self, message: &[u8]) -> Vec<u8>;
    /// The answer to a call that is refused without being read.
    fn refuse(&mut self, code: ErrorCode) -> Vec<u8>;
    /// A line for the log.
    fn log(&mut self, line: &str);
}

struct Guest<'a> {
    host: Box<dyn Host + 'a>,
    limits: StoreLimits,
    /// What `read` copies: the event, then the answer to the last call.
    inbox: Vec<u8>,
    answer: Option<Vec<u8>>,
    calls: u32,
    start: Instant,
}

/// The code of an extension, checked and ready to run.
#[derive(Clone, Debug)]
pub struct Program {
    module: Module,
}

fn invalid(reason: &'static str) -> AppError {
    AppError::new(ErrorCode::PluginInvalid).param("reason", reason)
}

fn failed(cause: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::PluginFailed).with_cause(cause.into())
}

impl Program {
    /// Reads and checks the code of an extension.
    ///
    /// # Errors
    ///
    /// `PLUGIN_INVALID` (`module`): not WebAssembly, or with something else
    /// than what the API offers.
    pub fn new(code: &[u8]) -> Result<Self, AppError> {
        let mut config = Config::default();
        config
            .consume_fuel(true)
            .allow_start_fn(false)
            .ignore_custom_sections(true)
            .wasm_multi_memory(false)
            .enforced_limits(EnforcedLimits::strict())
            .set_max_recursion_depth(1_000);
        let module = Module::new(&Engine::new(&config), code)
            .map_err(|e| invalid("module").with_cause(e.to_string()))?;
        let program = Self { module };
        let known = program
            .module
            .imports()
            .all(|i| i.module() == NAMESPACE && ["read", "call", "answer", "log"].contains(&i.name()));
        let entry = program.module.exports().any(|e| e.name() == ENTRY);
        let memory = program
            .module
            .exports()
            .any(|e| e.name() == "memory" && e.ty().memory().is_some());
        if known && entry && memory {
            Ok(program)
        } else {
            Err(invalid("module"))
        }
    }

    /// Gives `event` to the extension; what it answers.
    ///
    /// # Errors
    ///
    /// `PLUGIN_FAILED`: it stopped on an error, went past a limit, or did
    /// not answer.
    pub fn run(&self, event: Vec<u8>, host: Box<dyn Host + '_>) -> Result<Vec<u8>, AppError> {
        self.run_with(event, host, FUEL)
    }

    fn run_with(&self, event: Vec<u8>, host: Box<dyn Host + '_>, fuel: u64) -> Result<Vec<u8>, AppError> {
        let engine = self.module.engine();
        let length = i32::try_from(event.len()).map_err(|_| failed("event too large"))?;
        let guest = Guest {
            host,
            limits: StoreLimitsBuilder::new()
                .memory_size(MAX_MEMORY)
                .table_elements(10_000)
                .instances(1)
                .memories(1)
                .tables(4)
                .build(),
            inbox: event,
            answer: None,
            calls: 0,
            start: Instant::now(),
        };
        let mut store = Store::new(engine, guest);
        store.limiter(|g| &mut g.limits);
        store.set_fuel(fuel).map_err(|e| failed(e.to_string()))?;
        let mut linker = Linker::new(engine);
        link(&mut linker).map_err(|e| failed(e.to_string()))?;
        linker
            .instantiate_and_start(&mut store, &self.module)
            .and_then(|instance| instance.get_typed_func::<i32, ()>(&store, ENTRY))
            .and_then(|entry| entry.call(&mut store, length))
            .map_err(|e| {
                failed(match e.as_trap_code() {
                    Some(TrapCode::OutOfFuel) => "too much work".to_string(),
                    _ => e.to_string(),
                })
            })?;
        store.into_data().answer.ok_or_else(|| failed("no answer"))
    }
}

fn memory(caller: &Caller<'_, Guest<'_>>) -> Result<Memory, Error> {
    caller
        .get_export("memory")
        .and_then(Extern::into_memory)
        .ok_or_else(|| Error::new("no memory"))
}

/// Counts work done outside the code of the extension.
fn charge(caller: &mut Caller<'_, Guest<'_>>, bytes: usize) -> Result<(), Error> {
    let cost = CALL_FUEL.saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
    let left = caller
        .get_fuel()?
        .checked_sub(cost)
        .ok_or_else(|| Error::from(TrapCode::OutOfFuel))?;
    caller.set_fuel(left)
}

/// A message of the extension.
fn take(caller: &mut Caller<'_, Guest<'_>>, at: u32, length: u32) -> Result<Vec<u8>, Error> {
    let (at, length) = (at as usize, length as usize);
    if length > MAX_MESSAGE {
        return Err(Error::new("message too large"));
    }
    charge(caller, length)?;
    let memory = memory(caller)?;
    let end = at
        .checked_add(length)
        .ok_or_else(|| Error::new("out of memory"))?;
    memory
        .data(&*caller)
        .get(at..end)
        .map(<[u8]>::to_vec)
        .ok_or_else(|| Error::new("message out of the memory"))
}

fn link(linker: &mut Linker<Guest<'_>>) -> Result<(), Error> {
    linker.func_wrap(
        NAMESPACE,
        "read",
        |mut caller: Caller<'_, Guest<'_>>, at: u32| -> Result<(), Error> {
            let inbox = std::mem::take(&mut caller.data_mut().inbox);
            charge(&mut caller, inbox.len())?;
            memory(&caller)?
                .write(&mut caller, at as usize, &inbox)
                .map_err(|e| Error::new(e.to_string()))
        },
    )?;
    linker.func_wrap(
        NAMESPACE,
        "call",
        |mut caller: Caller<'_, Guest<'_>>, at: u32, length: u32| -> Result<u32, Error> {
            let message = take(&mut caller, at, length)?;
            let guest = caller.data_mut();
            guest.calls = guest.calls.saturating_add(1);
            let mut answer = if guest.calls > MAX_CALLS || guest.start.elapsed() > DEADLINE {
                guest.host.refuse(ErrorCode::Timeout)
            } else {
                guest.host.call(&message)
            };
            if answer.len() > MAX_MESSAGE {
                answer = guest.host.refuse(ErrorCode::InvalidArgument);
            }
            let size = u32::try_from(answer.len()).map_err(|_| Error::new("answer too large"))?;
            guest.inbox = answer;
            Ok(size)
        },
    )?;
    linker.func_wrap(
        NAMESPACE,
        "answer",
        |mut caller: Caller<'_, Guest<'_>>, at: u32, length: u32| -> Result<(), Error> {
            let answer = take(&mut caller, at, length)?;
            caller.data_mut().answer = Some(answer);
            Ok(())
        },
    )?;
    linker.func_wrap(
        NAMESPACE,
        "log",
        |mut caller: Caller<'_, Guest<'_>>, at: u32, length: u32| -> Result<(), Error> {
            let text = take(&mut caller, at, length)?;
            let line: String = String::from_utf8_lossy(&text)
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_LOG)
                .collect();
            caller.data_mut().host.log(&line);
            Ok(())
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Default)]
    struct Echo {
        seen: Arc<Mutex<Vec<String>>>,
    }

    impl Host for Echo {
        fn call(&mut self, message: &[u8]) -> Vec<u8> {
            self.seen
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(message).into_owned());
            b"pong".to_vec()
        }
        fn refuse(&mut self, code: ErrorCode) -> Vec<u8> {
            self.seen.lock().unwrap().push(code.as_str().to_string());
            Vec::new()
        }
        fn log(&mut self, line: &str) {
            self.seen.lock().unwrap().push(format!("log {line}"));
        }
    }

    const IMPORTS: &str = r#"
        (import "nexora" "read" (func $read (param i32)))
        (import "nexora" "call" (func $call (param i32 i32) (result i32)))
        (import "nexora" "answer" (func $answer (param i32 i32)))
        (import "nexora" "log" (func $log (param i32 i32)))
        (memory (export "memory") 1)"#;

    fn program(body: &str) -> Result<Program, AppError> {
        Program::new(&wat::parse_str(format!("(module {IMPORTS} {body})")).unwrap())
    }

    fn run(body: &str, fuel: u64) -> (Result<Vec<u8>, AppError>, Vec<String>) {
        let host = Echo::default();
        let seen = host.seen.clone();
        let result = program(body)
            .unwrap()
            .run_with(b"event".to_vec(), Box::new(host), fuel);
        let seen = seen.lock().unwrap().clone();
        (result, seen)
    }

    #[test]
    fn an_event_is_read_and_answered() {
        let (answer, seen) = run(
            r#"(data (i32.const 100) "ping") (data (i32.const 200) "a\nb")
            (func (export "nexora_run") (param $n i32)
                (call $read (i32.const 0))
                (call $log (i32.const 200) (i32.const 3))
                (call $read (i32.add (i32.const 5) (i32.sub (call $call (i32.const 100) (i32.const 4)) (i32.const 4))))
                (call $answer (i32.const 0) (i32.add (local.get $n) (i32.const 4))))"#,
            FUEL,
        );
        assert_eq!(answer.unwrap(), b"eventpong");
        assert_eq!(seen, ["log ab", "ping"]);
    }

    #[test]
    fn what_goes_past_the_limits_is_stopped() {
        let failed = |body: &str| {
            let (answer, _) = run(body, 5_000_000);
            assert_eq!(answer.unwrap_err().code(), ErrorCode::PluginFailed, "{body}");
        };
        // Never ends.
        failed(r#"(func (export "nexora_run") (param i32) (loop $l (br $l)))"#);
        // Calls itself for ever.
        failed(r#"(func $f (export "nexora_run") (param i32) (call $f (i32.const 0)))"#);
        // Reads out of its memory.
        failed(
            r#"(func (export "nexora_run") (param i32) (call $answer (i32.const 65530) (i32.const 100)))"#,
        );
        failed(r#"(func (export "nexora_run") (param i32) (call $answer (i32.const -1) (i32.const 100)))"#);
        // Has the event written out of its memory.
        failed(r#"(func (export "nexora_run") (param i32) (call $read (i32.const 65534)))"#);
        // A message too large.
        failed(r#"(func (export "nexora_run") (param i32) (call $answer (i32.const 0) (i32.const -1)))"#);
        failed(r#"(func (export "nexora_run") (param i32) unreachable)"#);
        // Never answers.
        failed(r#"(func (export "nexora_run") (param i32))"#);
    }

    #[test]
    fn the_memory_stops_growing_at_its_limit() {
        let grow = |pages: usize| {
            run(
                &format!(
                    r#"(func (export "nexora_run") (param i32)
                        (i32.store (i32.const 0) (memory.grow (i32.const {pages})))
                        (call $answer (i32.const 0) (i32.const 4)))"#
                ),
                FUEL,
            )
            .0
            .unwrap()
        };
        assert_eq!(grow(100), 1_i32.to_le_bytes(), "the size before");
        assert_eq!(grow(MAX_MEMORY / 65_536), (-1_i32).to_le_bytes(), "refused");
    }

    #[test]
    fn the_calls_are_counted() {
        let (answer, seen) = run(
            r#"(func (export "nexora_run") (param i32) (local $i i32)
                (loop $l
                    (drop (call $call (i32.const 0) (i32.const 1)))
                    (local.set $i (i32.add (local.get $i) (i32.const 1)))
                    (br_if $l (i32.lt_u (local.get $i) (i32.const 202))))
                (call $answer (i32.const 0) (i32.const 1)))"#,
            FUEL,
        );
        assert!(answer.is_ok());
        assert_eq!(seen.iter().filter(|s| *s == "TIMEOUT").count(), 2);
    }

    #[test]
    fn code_that_wants_something_else_is_refused() {
        let refused = |code: &[u8]| {
            assert_eq!(Program::new(code).unwrap_err().code(), ErrorCode::PluginInvalid);
        };
        refused(b"");
        refused(b"MZ not webassembly");
        let whole = |text: &str| wat::parse_str(text).unwrap();
        // No entry, no memory.
        refused(&whole(r#"(module (memory (export "memory") 1))"#));
        refused(&whole(r#"(module (func (export "nexora_run") (param i32)))"#));
        // A function of the system.
        refused(&whole(
            r#"(module (import "wasi_snapshot_preview1" "fd_write" (func (param i32)))
                (memory (export "memory") 1) (func (export "nexora_run") (param i32)))"#,
        ));
        // Code run before the first event.
        refused(&whole(
            r#"(module (memory (export "memory") 1) (func $s) (start $s)
                (func (export "nexora_run") (param i32)))"#,
        ));
    }

    #[test]
    fn a_memory_too_large_from_the_start_is_refused() {
        let code = wat::parse_str(
            r#"(module (memory (export "memory") 2000) (func (export "nexora_run") (param i32)))"#,
        )
        .unwrap();
        let result = Program::new(&code).and_then(|p| p.run(Vec::new(), Box::new(Echo::default())));
        assert_eq!(result.unwrap_err().code(), ErrorCode::PluginFailed);
    }
}
