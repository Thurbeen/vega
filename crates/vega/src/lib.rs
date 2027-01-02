pub mod address;
pub mod checks;
pub mod clean;
pub mod cli;
pub mod core;
pub mod demo;
pub mod desk;
pub mod files;
pub mod first;
pub mod fleet;
pub mod follow;
pub mod home;
pub mod inbox;
mod look;
pub mod markdown;
pub mod pack;
pub mod pages;
pub mod paths;
pub mod plan;
pub mod plan_mode;
pub mod plans_with;
pub mod reader;
#[cfg(target_os = "linux")]
mod remove;
mod removed;
pub mod repository;
pub mod settings;
pub mod setup;
mod sign_in;
pub mod supplies;
mod terminal_window;
pub mod text;
pub mod trust;
pub mod web;

pub use cli::run;

pub fn version() -> &'static str {
    option_env!("VEGA_RELEASE_VERSION").unwrap_or("dev")
}
