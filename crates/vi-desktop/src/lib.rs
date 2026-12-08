#![cfg(windows)]

mod app;
pub mod desk;
pub mod game;
pub mod resources;
pub mod snippets;
pub mod typings;
pub mod watch;

pub use app::run_app;
