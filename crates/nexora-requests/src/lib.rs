//! The HTTP requests of a project: kept in the database, filled with the
//! variables of a profile, sent when the user asks, and read from an
//! `OpenAPI` description.

mod fill;
mod model;
mod openapi;
mod send;
mod store;
mod yaml;

pub use fill::{fill, filled, variables};
pub use model::{Draft, METHODS, Request, headers_of};
pub use openapi::{MAX_DESCRIPTION, descriptions, read_openapi};
pub use send::{Answer, MAX_ANSWER, Ready, Sender};
pub use store::{MAX_REQUESTS, Requests};
