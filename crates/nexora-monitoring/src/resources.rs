//! What the application and the programs it started use: processor and
//! memory, measured only while somebody looks.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use nexora_core::AppError;
use nexora_platform::procs::{self, Measure, ProcInfo};

/// Something started by the application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    /// Its process.
    pub pid: u32,
    /// Its name.
    pub name: String,
}

/// Who uses the resources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The application itself.
    App,
    /// A terminal and what runs in it, by its name.
    Terminal(String),
    /// The other programs it started: Git, language servers.
    Tools,
}

/// What an owner uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    /// Who.
    pub owner: Owner,
    /// Part of the whole processor, from 0 to 1; `None` at the first
    /// measure.
    pub cpu: Option<f64>,
    /// Bytes of memory.
    pub memory: u64,
    /// Processes.
    pub processes: usize,
}

/// Measures again and again; the processor needs two measures.
#[derive(Debug, Default)]
pub struct Sampler {
    before: HashMap<u32, Duration>,
    at: Option<Instant>,
}

/// The processes of each owner.
fn owners(all: &[ProcInfo], app: u32, terminals: &[Root]) -> Vec<(Owner, Vec<u32>)> {
    let mut out = vec![(Owner::App, vec![app])];
    let mut seen = HashSet::from([app]);
    for root in terminals {
        let mut pids = vec![root.pid];
        pids.extend(procs::descendants_in(all, root.pid).iter().map(|p| p.pid));
        pids.retain(|p| seen.insert(*p));
        out.push((Owner::Terminal(root.name.clone()), pids));
    }
    let tools: Vec<u32> = procs::descendants_in(all, app)
        .iter()
        .map(|p| p.pid)
        .filter(|p| seen.insert(*p))
        .collect();
    if !tools.is_empty() {
        out.push((Owner::Tools, tools));
    }
    out
}

impl Sampler {
    /// Measures the application (`app`), its `terminals`, then the other
    /// programs it started.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if the processes cannot be listed.
    pub fn sample(&mut self, app: u32, terminals: &[Root]) -> Result<Vec<Use>, AppError> {
        let owners = owners(&procs::all()?, app, terminals);
        let pids: Vec<u32> = owners.iter().flat_map(|(_, p)| p.iter().copied()).collect();
        let measures = procs::measure(&pids);
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        Ok(self.uses(owners, &measures, Instant::now(), cores))
    }

    fn uses(
        &mut self,
        owners: Vec<(Owner, Vec<u32>)>,
        measures: &[Measure],
        now: Instant,
        cores: usize,
    ) -> Vec<Use> {
        let elapsed = self.at.map(|at| now.duration_since(at)).filter(|d| !d.is_zero());
        let by_pid: HashMap<u32, &Measure> = measures.iter().map(|m| (m.pid, m)).collect();
        #[allow(clippy::cast_precision_loss, reason = "a number of cores")]
        let share = |spent: Duration, over: Duration| {
            (spent.as_secs_f64() / over.as_secs_f64() / cores.max(1) as f64).clamp(0.0, 1.0)
        };
        let out = owners
            .into_iter()
            .map(|(owner, pids)| {
                let found: Vec<&&Measure> = pids.iter().filter_map(|p| by_pid.get(p)).collect();
                // A process seen for the first time says nothing yet.
                let spent = found
                    .iter()
                    .filter_map(|m| Some(m.cpu.saturating_sub(*self.before.get(&m.pid)?)))
                    .sum();
                Use {
                    owner,
                    cpu: elapsed.map(|over| share(spent, over)),
                    memory: found.iter().map(|m| m.memory).sum(),
                    processes: found.len(),
                }
            })
            .collect();
        self.before = measures.iter().map(|m| (m.pid, m.cpu)).collect();
        self.at = Some(now);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, parent: u32) -> ProcInfo {
        ProcInfo {
            pid,
            parent,
            name: format!("p{pid}.exe"),
        }
    }

    #[test]
    fn each_process_belongs_to_one_owner() {
        let all = [proc(1, 0), proc(2, 1), proc(3, 2), proc(4, 1), proc(5, 9)];
        let shell = Root {
            pid: 2,
            name: "PowerShell".into(),
        };
        assert_eq!(
            owners(&all, 1, &[shell]),
            [
                (Owner::App, vec![1]),
                (Owner::Terminal("PowerShell".into()), vec![2, 3]),
                (Owner::Tools, vec![4]),
            ]
        );
    }

    #[test]
    fn the_processor_is_measured_between_two_samples() {
        let mut s = Sampler::default();
        let m = |pid, ms, memory| Measure {
            pid,
            cpu: Duration::from_millis(ms),
            memory,
        };
        let who = || vec![(Owner::App, vec![1]), (Owner::Tools, vec![2, 3])];
        let start = Instant::now();
        let first = s.uses(who(), &[m(1, 500, 10), m(2, 100, 5)], start, 4);
        assert_eq!((first[0].cpu, first[0].memory), (None, 10));
        let next = s.uses(
            who(),
            &[m(1, 2500, 20), m(2, 100, 5), m(3, 900, 7)],
            start + Duration::from_secs(1),
            4,
        );
        assert_eq!(next[0].cpu, Some(0.5));
        assert_eq!(
            (next[1].cpu, next[1].memory, next[1].processes),
            (Some(0.0), 12, 2)
        );
    }

    #[test]
    fn this_process_is_measured() {
        let mut s = Sampler::default();
        let uses = s.sample(std::process::id(), &[]).unwrap();
        assert!(uses[0].memory > 0, "{uses:?}");
    }
}
