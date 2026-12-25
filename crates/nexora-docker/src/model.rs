//! What the engine says of containers and images.

use std::collections::BTreeMap;

use serde::Deserialize;

/// What a container does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// It runs.
    Running,
    /// Frozen.
    Paused,
    /// Ends and starts again.
    Restarting,
    /// Made, ended or broken.
    #[default]
    Stopped,
}

/// A port of the computer that leads to a container.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Port {
    /// On the computer.
    pub public: u16,
    /// In the container.
    pub private: u16,
    /// `tcp`, `udp` or `sctp`.
    pub kind: String,
}

/// A container.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Container {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The image it comes from.
    pub image: String,
    /// What it does.
    pub state: State,
    /// The words of the engine: `Up 2 hours (healthy)`.
    pub status: String,
    /// Its ports open on the computer.
    pub ports: Vec<Port>,
    /// Its Compose project; empty: none.
    pub group: String,
    /// The folder of that project; empty: unknown.
    pub folder: String,
}

/// An image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    /// Its id.
    pub id: String,
    /// Its names; none for one left behind by a newer build.
    pub names: Vec<String>,
    /// Bytes.
    pub size: u64,
    /// Unix seconds.
    pub created: i64,
}

/// What can be asked of a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Runs it.
    Start,
    /// Ends it, by force after ten seconds.
    Stop,
    /// Ends it, then runs it.
    Restart,
    /// Removes it, ended; its volumes stay.
    Remove,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawPort {
    #[serde(default)]
    public_port: u16,
    #[serde(default)]
    private_port: u16,
    #[serde(default)]
    r#type: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct RawContainer {
    id: String,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    image: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    status: String,
    // The engine writes `null` for none.
    ports: Option<Vec<RawPort>>,
    labels: Option<BTreeMap<String, String>>,
}

impl From<RawContainer> for Container {
    fn from(raw: RawContainer) -> Self {
        let label = |key: &str| {
            raw.labels
                .as_ref()
                .and_then(|l| l.get(key))
                .cloned()
                .unwrap_or_default()
        };
        // Once for each address: IPv4 and IPv6.
        let mut ports: Vec<Port> = raw
            .ports
            .iter()
            .flatten()
            .filter(|p| p.public_port != 0)
            .map(|p| Port {
                public: p.public_port,
                private: p.private_port,
                kind: p.r#type.clone(),
            })
            .collect();
        ports.sort();
        ports.dedup();
        let name = raw.names.first().map(|n| n.trim_start_matches('/').to_string());
        Self {
            name: name.unwrap_or_else(|| raw.id.chars().take(12).collect()),
            state: match raw.state.as_str() {
                "running" => State::Running,
                "paused" => State::Paused,
                "restarting" => State::Restarting,
                _ => State::Stopped,
            },
            group: label("com.docker.compose.project"),
            folder: label("com.docker.compose.project.working_dir"),
            id: raw.id,
            image: raw.image,
            status: raw.status,
            ports,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct RawImage {
    id: String,
    repo_tags: Option<Vec<String>>,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    created: i64,
}

impl From<RawImage> for Image {
    fn from(raw: RawImage) -> Self {
        let names = raw.repo_tags.unwrap_or_default();
        Self {
            id: raw.id,
            names: names.into_iter().filter(|n| n != "<none>:<none>").collect(),
            size: raw.size,
            created: raw.created,
        }
    }
}
