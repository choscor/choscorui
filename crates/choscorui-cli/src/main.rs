#![forbid(unsafe_code)]

mod app;
mod arguments;
mod package;
mod project;

use arguments::{Command, USAGE};
use std::process::ExitCode;

fn start(command: Command) -> Result<bool, Box<dyn std::error::Error>> {
    match command {
        Command::Run(run) => Ok(app::run(&run.settings()?, run.mode)?),
        Command::Build(folder) => {
            let built = package::build(&folder)?;
            println!("{}", built.display());
            Ok(true)
        }
        Command::Version => {
            println!("choscorui {}", env!("CARGO_PKG_VERSION"));
            Ok(true)
        }
        Command::Help => {
            println!("{USAGE}");
            Ok(true)
        }
    }
}

fn finish(result: Result<bool, impl std::fmt::Display>) -> ExitCode {
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let program = std::env::current_exe().and_then(|program| program.canonicalize());
    let packed = program.ok().as_deref().and_then(app::packed_folder);
    if let Some(folder) = packed {
        return finish(app::run_packed(&folder).map(|()| true));
    }
    let Some(command) = Command::parse(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    finish(start(command))
}
