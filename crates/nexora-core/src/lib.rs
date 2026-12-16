//! Shared foundations: application errors with stable codes, identifiers,
//! clock and event bus (path validation arrives with MIG-021). Depends on no
//! other NEXORA crate.

pub mod clock;
pub mod error;
pub mod events;
pub mod id;

pub use clock::{Clock, FakeClock, SystemClock};
pub use error::{AppError, ErrorCode, Result};
pub use events::{Bus, Event, EventName, Subscription};
pub use id::Id;
