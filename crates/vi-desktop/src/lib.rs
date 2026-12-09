#![cfg(windows)]

mod app;
pub mod desk;
pub mod game;
mod places;
pub mod resources;
pub mod search;
pub mod snippets;
pub mod typings;
pub mod watch;

pub use app::run_app;
