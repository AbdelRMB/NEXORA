//! Statistics computed on this computer, from what NEXORA already knows:
//! projects, commits, tasks, terminals, the time spent when the user asks
//! for it, and the resources the application uses. Nothing is ever sent.

pub mod inventory;
pub mod period;
pub mod resources;
pub mod store;
pub mod tasks;
pub mod usage;

pub use inventory::Inventory;
pub use period::{Bucket, Period, buckets};
pub use store::Store;
