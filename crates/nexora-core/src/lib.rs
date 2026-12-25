//! Shared foundations: application errors with stable codes, identifiers,
//! clock, event bus and path validation (`pathguard`). Depends on no
//! other NEXORA crate.

pub mod cancel;
pub mod clock;
pub mod error;
pub mod events;
#[cfg(any(test, feature = "fuzz"))]
pub mod fuzz;
pub mod github_host;
pub mod id;
pub mod pathguard;
pub mod terminal_text;

pub use cancel::CancelToken;
pub use clock::{Clock, FakeClock, SystemClock};
pub use error::{AppError, ErrorCode, Result};
pub use events::{Bus, Event, EventName, Subscription};
pub use id::Id;
