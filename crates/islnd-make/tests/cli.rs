use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use tempfile::TempDir;

const ICON: &[u8] = b"icns\0\0\0\x08";

struct Setup {
    dir: TempDir,
    root: PathBuf,
}

struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
}

fn template(dir: &Path, version: &str) {
    fs::create_dir_all(dir.join("presets")).unwrap();
    fs::copy("/usr/bin/true", dir.join("islnd-runtime")).unwrap();
    fs::write(dir.join("presets/gmail.icns"), ICON).unwrap();
    fs::write(dir.join("version"), format!("{version}\n")).unwrap();
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    template(&root.join("template"), "1.0.0");
    Setup { dir, root }
}

impl Setup {
    fn command(&self, program: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(&self.root)
            .env("HOME", self.dir.path())
            .env("ISLND_DATA", self.root.join("data"))
            .env("ISLND_APPS", self.root.join("Applications"))
            .env("ISLND_TEMPLATE", self.root.join("template"));
        command
    }

    fn run(&self, args: &[&str]) -> Ran {
        ran(self.command(Path::new(env!("CARGO_BIN_EXE_islnd-make")), args))
    }

    fn records(&self) -> usize {
        fs::read_dir(self.root.join("data/apps")).map_or(0, Iterator::count)
    }

    fn app(&self, name: &str) -> PathBuf {
        self.root.join(format!("Applications/{name}.app"))
    }
}

fn ran(mut command: Command) -> Ran {
    let output = command.output().unwrap();
    Ran {
        code: output.status.code(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

#[test]
fn create_prints_the_path_and_writes_one_record() {
    let s = setup();
    let ran = s.run(&["create", "--preset", "gmail", "--name", "Work Gmail"]);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert_eq!(ran.out, format!("{}\n", s.app("Work Gmail").display()));
    assert_eq!(ran.err, "");
    assert!(s.app("Work Gmail").join("Contents/Info.plist").is_file());
    assert_eq!(s.records(), 1);
}

#[test]
fn a_taken_name_fails_and_writes_no_record() {
    let s = setup();
    fs::create_dir_all(s.app("Work Gmail")).unwrap();
    let ran = s.run(&["create", "--preset", "gmail", "--name", "Work Gmail"]);
    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.out, "");
    assert_eq!(
        ran.err,
        "There's already an app called Work Gmail. Choose another name.\n"
    );
    assert_eq!(s.records(), 0);
}

#[test]
fn creates_from_an_address_and_an_icon_file() {
    let s = setup();
    fs::write(s.root.join("mine.icns"), ICON).unwrap();
    let ran = s.run(&[
        "create",
        "--url",
        "example.com",
        "--name",
        "Example",
        "--icon",
        "mine.icns",
    ]);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    let listed = s.run(&["list"]);
    assert_eq!(
        listed.out,
        format!(
            "Example\thttps://example.com/\t{}\n",
            s.app("Example").display()
        )
    );
}

#[test]
fn list_says_when_an_app_is_not_installed() {
    let s = setup();
    assert_eq!(s.run(&["list"]).out, "");
    s.run(&["create", "--preset", "gmail", "--name", "Mail"]);
    fs::remove_dir_all(s.app("Mail")).unwrap();
    let ran = s.run(&["list"]);
    assert_eq!(ran.code, Some(0));
    assert_eq!(ran.out, "Mail\thttps://mail.google.com/\tnot installed\n");
}

#[test]
fn refresh_prints_a_line_per_app_and_carries_on_after_a_failure() {
    let s = setup();
    for name in ["Alpha", "Beta", "Gamma"] {
        s.run(&["create", "--preset", "gmail", "--name", name]);
    }
    let ran = s.run(&["refresh"]);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert_eq!(
        ran.out,
        "Alpha: already up to date\nBeta: already up to date\nGamma: already up to date\n"
    );

    fs::write(s.root.join("template/version"), "2.0.0\n").unwrap();
    fs::remove_dir_all(s.app("Beta")).unwrap();
    let ran = s.run(&["refresh"]);
    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.out, "Alpha: updated\nGamma: updated\n");
    assert_eq!(ran.err, "Beta: Beta isn't installed.\n");
    assert!(!s.app("Beta").exists());
}

#[test]
fn unknown_arguments_print_usage() {
    let s = setup();
    for args in [
        &[] as &[&str],
        &["remove"],
        &["list", "--all"],
        &["refresh", "Mail"],
        &["create"],
        &["create", "--preset", "gmail"],
        &["create", "--preset", "gmail", "--name"],
        &["create", "--preset", "gmail", "--name", "A", "--name", "B"],
        &["create", "--url", "example.com", "--name", "A"],
        &["create", "--preset", "gmail", "--name", "A", "--icon", "a"],
        &[
            "create", "--preset", "gmail", "--name", "A", "--colour", "b",
        ],
    ] {
        let ran = s.run(args);
        assert_eq!(ran.code, Some(2), "{args:?}");
        assert!(ran.err.starts_with("Usage:"), "{args:?}: {}", ran.err);
        assert_eq!(ran.out, "", "{args:?}");
    }
    assert!(!s.root.join("Applications").exists());
    assert!(!s.root.join("data").exists());
}

#[test]
fn an_unknown_preset_is_reported() {
    let s = setup();
    let ran = s.run(&["create", "--preset", "nope", "--name", "Mail"]);
    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.err, "There's no preset called nope.\n");
}

#[test]
fn folders_from_the_environment_must_be_absolute() {
    let s = setup();
    for variable in ["ISLND_DATA", "ISLND_APPS"] {
        let mut command = s.command(Path::new(env!("CARGO_BIN_EXE_islnd-make")), &["list"]);
        command.env(variable, "relative");
        let ran = ran(command);
        assert_eq!(ran.code, Some(1), "{variable}");
        assert_eq!(ran.err, format!("{variable} must be an absolute path.\n"));
    }
}

#[test]
fn the_template_beside_the_command_is_the_default() {
    let s = setup();
    let beside = s.root.join("bin");
    template(&beside.join("template"), "3.0.0");
    let program = beside.join("islnd-make");
    fs::copy(env!("CARGO_BIN_EXE_islnd-make"), &program).unwrap();
    let mut command = s.command(&program, &["create", "--preset", "gmail", "--name", "Mail"]);
    command.env_remove("ISLND_TEMPLATE");
    let ran = ran(command);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    let info = fs::read_to_string(s.app("Mail").join("Contents/Info.plist")).unwrap();
    assert!(info.contains("3.0.0"));
}
