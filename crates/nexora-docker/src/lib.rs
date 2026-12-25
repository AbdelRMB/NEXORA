//! The Docker engine of this computer, through its API: containers, images
//! and logs. Never a remote engine, and never the `docker` program.

mod engine;
mod http;
mod logs;
mod model;

pub use engine::{Docker, Place};
pub use model::{Action, Container, Image, Port, State};
