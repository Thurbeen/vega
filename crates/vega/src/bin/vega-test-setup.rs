use std::process::ExitCode;
use std::time::Duration;

use vega::supplies::{Script, Supplies};

fn named(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let supplies = Supplies {
        thurstack: Script {
            url: named("TEST_THURSTACK_URL"),
            sha256: Some(named("TEST_THURSTACK_SHA256")),
        },
        claude: Script {
            url: named("TEST_CLAUDE_URL"),
            sha256: None,
        },
        installer: named("TEST_INSTALLER").into(),
        wake_wait: Duration::from_secs(5),
    };
    match vega::cli::run_with(&args, &supplies) {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
    }
}
