//! ONScripter-EN command line entry point.

use std::process::ExitCode;

fn main() -> ExitCode {
    match onscripter::cli::run(std::env::args_os().skip(1)) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("onscripter: {err}");
            ExitCode::from(1)
        }
    }
}
