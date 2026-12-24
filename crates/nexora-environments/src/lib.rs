//! Development tools found on the computer (version, path, every
//! installation), versions the projects expect and how they compare, and
//! environment variables of projects. Nothing is ever installed.

pub mod catalog;
pub mod constraints;
pub mod detect;
pub mod envvars;
pub mod managers;
pub mod store;
pub mod versions;

pub use catalog::{Category, TOOLS, Tool};
pub use constraints::{Fit, fit};
pub use detect::{Detected, Install, State, detect, detect_all};
pub use managers::{Held, Manager, managers};
pub use store::{Environments, Profile, Var};
pub use versions::{Expected, expected};
