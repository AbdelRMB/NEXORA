//! Terminal manager: shells, pseudo terminals, sessions and their grids,
//! paths made clickable.

pub mod integration;
pub mod links;
pub mod manager;
pub mod marks;
pub mod ring;
pub mod session;
pub mod shells;
pub mod store;
pub mod suggest;

pub use alacritty_terminal;
pub use manager::{
    COMMAND_ENDED, CommandEnded, Limits, Manager, Options, PathTarget, SESSION_CLOSED, SESSION_EXITED,
    SESSION_STARTED, SessionEvent,
};
pub use marks::Command as RunCommand;
pub use session::{Origin, Session, TermSize, Waker};
pub use shells::{CustomShell, Detector, Shell, ShellKind, System, wsl_distributions};
