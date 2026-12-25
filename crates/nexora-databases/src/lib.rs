//! The databases of the user: how to reach them, their tables, and what
//! their queries answer. Every question has its own connection, closed
//! after: nothing stays open behind the user.

mod engine;
mod model;
mod store;

pub use engine::{Answer, MAX_ROWS, run, tables};
pub use model::{Column, Connection, Draft, Kind, Table};
pub use store::{Connections, MAX_CONNECTIONS};
