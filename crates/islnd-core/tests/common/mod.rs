use std::{env, fs::File};

/// Held by tests that start a stand-in app or ask which apps are running. A stand-in can
/// count as any app, so this is a file: it also keeps apart test runs going on at once.
pub fn processes() -> File {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(env::temp_dir().join("islnd-test-processes.lock"))
        .unwrap();
    file.lock().unwrap();
    file
}
