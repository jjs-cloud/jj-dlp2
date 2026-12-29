//! The shared model of jj-dlp: the stored settings types and the engine's commands and events.
//!
//! The app names this crate `api`. It cannot name the app, so the compiler keeps the contract free of
//! the engine, the domains and the front ends.

mod checking;
mod defaults;
mod engine;
mod ids;
mod output;
mod rules;
mod runtime;
mod settings;
mod site;
mod streamer;
#[cfg(test)]
mod tests;

/// The vocabulary of one-time setting resets.
pub mod reset_rules;

pub use checking::*;
pub use defaults::*;
pub use engine::*;
pub use ids::*;
pub use output::*;
pub use rules::*;
pub use runtime::*;
pub use settings::*;
pub use site::*;
pub use streamer::*;
