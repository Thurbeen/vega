pub mod cli;
pub mod core;
pub mod demo;
pub mod first_light;
pub mod fleet;
pub mod home;
pub mod inbox;
pub mod logo;
pub mod paths;
pub mod plan;
pub mod text;
pub mod tui;
pub mod web;

pub use cli::run;

pub fn version() -> &'static str {
    option_env!("VEGA_RELEASE_VERSION").unwrap_or("dev")
}
