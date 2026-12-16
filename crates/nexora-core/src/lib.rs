//! Shared foundations: application errors with stable codes, identifiers,
//! clock, event bus and path validation (`pathguard`). Depends on no
//! other NEXORA crate.

pub mod clock;
pub mod error;
pub mod events;
pub mod id;
pub mod pathguard;

pub use clock::{Clock, FakeClock, SystemClock};
pub use error::{AppError, ErrorCode, Result};
pub use events::{Bus, Event, EventName, Subscription};
pub use id::Id;
