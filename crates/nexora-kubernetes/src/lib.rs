//! Kubernetes, to look at: the contexts of the user, their pods and their
//! logs.
//!
//! Everything goes through the `kubectl` of the user, the only program that
//! knows every way to connect to a cluster (certificates, cloud accounts,
//! helpers). Only commands that read are ever given to it.

mod kubectl;
mod pod;

pub use kubectl::{Contexts, Kubectl, Pods};
pub use pod::{Health, Pod};
