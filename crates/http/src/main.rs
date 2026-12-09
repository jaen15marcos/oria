//! The one binary. Modes: `web` (and `worker`, when the queue exists).

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let mode = std::env::args().nth(1);
    match http::run(mode.as_deref()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("app: {message}");
            ExitCode::FAILURE
        }
    }
}
