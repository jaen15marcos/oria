//! A panic must not write its message anywhere (spec 7.8): the message can quote the data
//! being handled. This test runs itself as a child process that sets up logging as the
//! server does and panics, then reads everything the child wrote.
//!
//! It has no test harness (`harness = false`), so the child's output is only what the
//! logging wrote, and the panic hook it installs is the only one in its process.

use std::process::Command;

const CHILD: &str = "PANIC_HOOK_TEST_CHILD";
const SEEDED: &str = "seeded panic detail";

fn main() {
    if std::env::var_os(CHILD).is_some() {
        http::logging::init();
        let caught = std::panic::catch_unwind(|| panic!("{SEEDED}: cv text"));
        assert!(caught.is_err());
        return;
    }

    let exe = std::env::current_exe().expect("the path of this test");
    let output = Command::new(exe)
        .env(CHILD, "1")
        .output()
        .expect("the child runs");
    let stdout = String::from_utf8(output.stdout).expect("text");
    let stderr = String::from_utf8(output.stderr).expect("text");
    assert!(output.status.success(), "child failed: {stdout}{stderr}");

    assert_eq!(stderr, "", "a panic wrote to standard error");
    let lines: Vec<serde_json::Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is one JSON object"))
        .collect();
    assert_eq!(lines.len(), 1, "one line for the panic: {stdout}");
    assert_eq!(lines[0]["level"], "ERROR");
    assert_eq!(lines[0]["fields"]["message"], "panic");
    let location = lines[0]["fields"]["location"].as_str().expect("a location");
    assert!(location.contains("panic_hook.rs"), "{location}");
    assert!(
        !stdout.contains("seeded"),
        "the panic message is in the log: {stdout}"
    );
    println!("ok panic_hook: a panic writes one JSON line without its message");
}
