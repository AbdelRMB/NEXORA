//! The pods, read from the columns asked of `kubectl`.

/// The columns asked for: no value holds a space, and a list is joined by
/// commas. Far shorter than the JSON of the pods.
pub(crate) const COLUMNS: &str = "custom-columns=\
A:.metadata.namespace,\
B:.metadata.name,\
C:.status.phase,\
D:.status.reason,\
E:.metadata.deletionTimestamp,\
F:.metadata.creationTimestamp,\
G:.spec.nodeName,\
H:.spec.containers[*].name,\
I:.status.containerStatuses[*].ready,\
J:.status.containerStatuses[*].restartCount,\
K:.status.containerStatuses[*].state.waiting.reason";

/// Fields of a line of [`COLUMNS`].
const FIELDS: usize = 11;

/// How a pod is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Health {
    /// It failed, or cannot start.
    Failing,
    /// Not ready yet.
    Starting,
    /// Being deleted.
    Stopping,
    /// Every container is ready.
    Running,
    /// It ended well.
    Done,
}

/// A pod.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pod {
    /// Its namespace.
    pub namespace: String,
    /// Its name.
    pub name: String,
    /// How it is doing.
    pub health: Health,
    /// Its state in the words of Kubernetes: `Running`, `CrashLoopBackOff`…
    pub status: String,
    /// The names of its containers.
    pub containers: Vec<String>,
    /// How many of them are ready.
    pub ready: usize,
    /// How many times they were restarted.
    pub restarts: u64,
    /// The machine it runs on; empty: none yet.
    pub node: String,
    /// When it was created, as Kubernetes writes it (`2026-01-31T10:00:00Z`).
    pub created: String,
}

/// A field; `<none>` is empty.
fn field(text: &str) -> &str {
    if text == "<none>" { "" } else { text }
}

fn list(text: &str) -> impl Iterator<Item = &str> {
    field(text).split(',').filter(|s| !s.is_empty() && *s != "<none>")
}

fn health(phase: &str, waiting: &str, stopping: bool, all_ready: bool) -> Health {
    // Waiting for its image or its volumes is part of starting.
    let normal = ["", "ContainerCreating", "PodInitializing"].contains(&waiting);
    match phase {
        "Succeeded" => Health::Done,
        "Failed" | "Unknown" => Health::Failing,
        _ if stopping => Health::Stopping,
        _ if !normal => Health::Failing,
        "Running" if all_ready => Health::Running,
        _ => Health::Starting,
    }
}

/// The pods of the lines `kubectl` wrote; a line it did not write as asked
/// is left out.
pub(crate) fn read(text: &str) -> Vec<Pod> {
    let mut pods: Vec<Pod> = text.lines().filter_map(line).collect();
    pods.sort_by(|a, b| (a.health, &a.namespace, &a.name).cmp(&(b.health, &b.namespace, &b.name)));
    pods
}

fn line(text: &str) -> Option<Pod> {
    let fields: Vec<&str> = text.split_whitespace().collect();
    let fields: [&str; FIELDS] = fields.try_into().ok()?;
    let [
        namespace,
        name,
        phase,
        reason,
        deleted,
        created,
        node,
        containers,
        ready,
        restarts,
        waiting,
    ] = fields;
    let containers: Vec<String> = list(containers).map(ToString::to_string).collect();
    let ready = list(ready).filter(|r| *r == "true").count();
    let waiting = list(waiting).next().unwrap_or_default();
    let stopping = !field(deleted).is_empty();
    let phase = field(phase);
    let health = health(phase, waiting, stopping, ready == containers.len());
    let status = match health {
        Health::Stopping => "Terminating",
        _ if !waiting.is_empty() => waiting,
        _ if !field(reason).is_empty() => reason,
        _ => phase,
    };
    Some(Pod {
        namespace: namespace.to_string(),
        name: name.to_string(),
        health,
        status: status.to_string(),
        ready,
        restarts: list(restarts).filter_map(|r| r.parse::<u64>().ok()).sum(),
        containers,
        node: field(node).to_string(),
        created: field(created).to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: &str = "\
shop    web-1    Running   <none>  <none>                2026-12-01T10:00:00Z  node-a  web,proxy  true,true   0,1  <none>
shop    api-1    Running   <none>  <none>                2026-12-01T10:00:00Z  node-a  api        false       12   CrashLoopBackOff
shop    old-1    Running   <none>  2026-12-02T10:00:00Z  2026-12-01T10:00:00Z  node-a  old        true        0    <none>
shop    new-1    Pending   <none>  <none>                2026-12-01T10:00:00Z  node-a  new        false       0    ContainerCreating
shop    wait-1   Pending   <none>  <none>                2026-12-01T10:00:00Z  <none>  wait       <none>      <none>  <none>
jobs    clean-1  Succeeded <none>  <none>                2026-12-01T10:00:00Z  node-b  clean      false       0    <none>
jobs    full-1   Failed    Evicted <none>                2026-12-01T10:00:00Z  node-b  full       <none>      <none>  <none>
Warning: something else
";

    #[test]
    fn the_pods_are_read_those_that_fail_first() {
        let pods = read(LINES);
        let seen: Vec<(&str, Health, &str)> = pods
            .iter()
            .map(|p| (p.name.as_str(), p.health, p.status.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("full-1", Health::Failing, "Evicted"),
                ("api-1", Health::Failing, "CrashLoopBackOff"),
                ("new-1", Health::Starting, "ContainerCreating"),
                ("wait-1", Health::Starting, "Pending"),
                ("old-1", Health::Stopping, "Terminating"),
                ("web-1", Health::Running, "Running"),
                ("clean-1", Health::Done, "Succeeded"),
            ]
        );
        let web = &pods[5];
        assert_eq!((web.ready, web.restarts), (2, 1));
        assert_eq!(web.containers, ["web", "proxy"]);
        assert_eq!(pods[3].node, "");
    }
}
