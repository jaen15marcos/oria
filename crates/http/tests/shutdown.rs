//! The server stops when the process is told to (spec 7.10): SIGTERM from a balancer or
//! `docker stop`, SIGINT from Ctrl-C. This test runs itself as a child process that waits
//! on `http::stop_signal()`, sends the child each signal and reads how it ended.
//!
//! It has no test harness (`harness = false`), so the signal reaches a process with one
//! thread of its own. A process without the handlers is killed by either signal and does
//! not exit with status 0.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const CHILD: &str = "SHUTDOWN_TEST_CHILD";

fn main() {
    if std::env::var_os(CHILD).is_some() {
        return child();
    }
    for signal in ["TERM", "INT"] {
        stops_on(signal);
    }
    println!("ok shutdown: the stop signal waits, then resolves on SIGTERM and on SIGINT");
}

fn child() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let stop = http::stop_signal().expect("the signal handlers");
        println!("waiting");
        stop.await;
        println!("stopped");
    });
}

fn stops_on(signal: &str) {
    let exe = std::env::current_exe().expect("the path of this test");
    let mut child = Command::new(exe)
        .env(CHILD, "1")
        .stdout(Stdio::piped())
        .spawn()
        .expect("the child runs");
    let mut stdout = BufReader::new(child.stdout.take().expect("the child's output"));
    let mut line = String::new();
    stdout.read_line(&mut line).expect("text");
    assert_eq!(line, "waiting\n", "SIG{signal}: the child did not start");

    // Nothing was sent yet: the future must still be waiting.
    std::thread::sleep(Duration::from_millis(300));
    let early = child.try_wait().expect("the child's state");
    assert!(early.is_none(), "SIG{signal}: ended on its own: {early:?}");

    let sent = Command::new("kill")
        .args(["-s", signal, &child.id().to_string()])
        .status()
        .expect("kill runs");
    assert!(sent.success(), "SIG{signal}: kill failed");

    let status = wait(&mut child, signal);
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).expect("text");
    assert!(status.success(), "SIG{signal}: ended with {status}");
    assert_eq!(rest, "stopped\n", "SIG{signal}: the future did not resolve");
}

/// Waits for the child, and kills it and fails if it is still running after ten seconds.
fn wait(child: &mut Child, signal: &str) -> ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().expect("the child's state") {
            return status;
        }
        if Instant::now() > deadline {
            child.kill().expect("the child can be killed");
            panic!("SIG{signal}: the child was still running after ten seconds");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
