use std::{
    env, io,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use islnd_core::{log, log_error, log_panics};

const RUN: &str = "ISLND_TRY_LOG";

/// Run in a process of its own, as it panics and its ID finds what it wrote.
#[test]
fn writes_when_asked() {
    if env::var_os(RUN).is_none() {
        return;
    }
    log_panics();
    log("the first");
    log_error("the second", &io::Error::other("secret.test"));
    panic!("the third holds secret.test");
}

#[test]
fn errors_and_panics_reach_the_unified_log_without_what_they_quote() {
    let mut child = Command::new(env::current_exe().unwrap());
    child.args(["--exact", "writes_when_asked"]).env(RUN, "1");
    let mut child = child
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let id = child.id();
    assert!(!child.wait().unwrap().success());

    let wanted = format!("subsystem == \"com.thomasguillot.islnd\" AND processIdentifier == {id}");
    let start = Instant::now();
    let said = loop {
        let shown = Command::new("/usr/bin/log")
            .args(["show", "--last", "1m", "--style", "compact", "--predicate"])
            .arg(&wanted)
            .output()
            .unwrap();
        let said = String::from_utf8(shown.stdout).unwrap();
        if said.contains("panicked") || start.elapsed() > Duration::from_secs(20) {
            break said;
        }
        sleep(Duration::from_millis(200));
    };
    assert!(said.contains("the first"), "{said}");
    let second = "the second: Custom { kind: Other, error: \u{2026} }";
    assert!(said.contains(second), "{said}");
    assert!(
        said.contains("panicked at crates/islnd-core/tests/log.rs:"),
        "{said}"
    );
    assert!(!said.contains("secret"), "{said}");
}
