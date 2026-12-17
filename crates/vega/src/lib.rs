pub mod core;
pub mod fleet;
pub mod home;
pub mod logo;
pub mod paths;
pub mod plan;
pub mod text;
pub mod web;

pub fn version() -> &'static str {
    option_env!("VEGA_RELEASE_VERSION").unwrap_or("dev")
}

pub fn run(args: &[String]) -> Result<String, String> {
    match args.first().map(String::as_str) {
        Some("version") => Ok(format!("vega {}", version())),
        Some(other) => Err(format!("unknown command: {other}")),
        None => Err("this build knows one command: version".to_owned()),
    }
}
