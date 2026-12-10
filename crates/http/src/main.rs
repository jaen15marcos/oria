//! The one binary. Modes: `web`, `worker`, `migrate`, `companies`, and `extract` (started by
//! the server itself to read a PDF in a separate, limited process).

use std::process::ExitCode;

fn main() -> ExitCode {
    let mode = std::env::args().nth(1);
    // Before any runtime or thread exists, so the child's limits cover everything it does.
    if mode.as_deref() == Some(http::extract::MODE) {
        return http::extract::child();
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("app: cannot start: {error}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(http::run(mode.as_deref())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("app: {message}");
            ExitCode::FAILURE
        }
    }
}
