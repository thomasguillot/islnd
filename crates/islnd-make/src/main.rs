use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, Write},
    path::{self, PathBuf},
    process::ExitCode,
};

use islnd_core::{
    AppRecord, Error, IconSource, Paths, Refreshed, Store, SystemRunning, Template, create,
    find_installed, macos_major, parse_address, presets, refresh,
};

const USAGE: &str = "Usage:
  islnd-make create --preset <preset> --name <name> [--no-tabs]
  islnd-make create --url <address> --name <name> --icon <file.icns> [--no-tabs]
  islnd-make list
  islnd-make refresh";

enum Command {
    CreatePreset {
        preset: String,
        name: String,
        tabs: bool,
    },
    CreateCustom {
        url: String,
        name: String,
        icon: PathBuf,
        tabs: bool,
    },
    List,
    Refresh,
}

fn main() -> ExitCode {
    let Some(command) = parse(env::args_os().skip(1)) else {
        complain(USAGE);
        return ExitCode::from(2);
    };
    match run(command) {
        Ok(code) => code,
        Err(e) => {
            complain(&one_line(&e));
            ExitCode::FAILURE
        }
    }
}

fn parse(args: impl Iterator<Item = OsString>) -> Option<Command> {
    let mut args = args.map(|arg| arg.into_string().ok());
    let command = args.next()??;
    let (mut preset, mut url, mut name, mut icon) = (None, None, None, None);
    let mut tabs = true;
    while let Some(flag) = args.next() {
        let slot = match flag?.as_str() {
            "--no-tabs" if command == "create" && tabs => {
                tabs = false;
                continue;
            }
            "--preset" => &mut preset,
            "--url" => &mut url,
            "--name" => &mut name,
            "--icon" => &mut icon,
            _ => return None,
        };
        if slot.replace(args.next()??).is_some() {
            return None;
        }
    }
    match (command.as_str(), preset, url, name, icon) {
        ("create", Some(preset), None, Some(name), None) => {
            Some(Command::CreatePreset { preset, name, tabs })
        }
        ("create", None, Some(url), Some(name), Some(icon)) => Some(Command::CreateCustom {
            url,
            name,
            icon: icon.into(),
            tabs,
        }),
        ("list", None, None, None, None) => Some(Command::List),
        ("refresh", None, None, None, None) => Some(Command::Refresh),
        _ => None,
    }
}

fn run(command: Command) -> Result<ExitCode, String> {
    let paths = paths()?;
    match command {
        Command::CreatePreset { preset, name, tabs } => {
            let preset = presets()
                .iter()
                .find(|p| p.slug == preset)
                .ok_or_else(|| format!("There's no preset called {preset}."))?;
            let icon = IconSource::Preset(preset.slug.to_owned());
            add(&name, preset.url, icon, tabs, &paths)
        }
        Command::CreateCustom {
            url,
            name,
            icon,
            tabs,
        } => {
            let icon = path::absolute(icon).map_err(text)?;
            add(&name, &url, IconSource::File(icon), tabs, &paths)
        }
        Command::List => {
            let store = Store::new(&paths);
            let code = report_unreadable(&store)?;
            for record in store.list() {
                let app = find_installed(&record, &paths).map_or_else(
                    || "not installed".to_owned(),
                    |app| app.display().to_string(),
                );
                say(&format!("{}\t{}\t{app}", record.name, record.url));
            }
            Ok(code)
        }
        Command::Refresh => refresh_all(&paths),
    }
}

fn add(
    name: &str,
    url: &str,
    icon: IconSource,
    tabs: bool,
    paths: &Paths,
) -> Result<ExitCode, String> {
    let url = parse_address(url).map_err(text)?;
    let mut record = AppRecord::new(name, url, icon).map_err(text)?;
    record.tabs = tabs;
    let (app, _) = create(&record, &template()?, paths).map_err(text)?;
    say(&app.display().to_string());
    Ok(ExitCode::SUCCESS)
}

fn refresh_all(paths: &Paths) -> Result<ExitCode, String> {
    let store = Store::new(paths);
    let mut code = report_unreadable(&store)?;
    let records = store.list();
    if records.is_empty() {
        return Ok(code);
    }
    let template = template()?;
    for record in records {
        let name = &record.name;
        match refresh(&record, &template, paths, &SystemRunning) {
            Ok(Refreshed::Updated) => say(&format!("{name}: updated")),
            Ok(Refreshed::Current) => say(&format!("{name}: already up to date")),
            Ok(Refreshed::Deferred) => say(&format!("{name}: running, not updated")),
            Err(e) => {
                complain(&format!("{name}: {}", one_line(&e.to_string())));
                code = ExitCode::FAILURE;
            }
        }
    }
    Ok(code)
}

// Unlike println!, these carry on when nothing is reading any more.
fn say(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

fn complain(line: &str) {
    let _ = writeln!(io::stderr(), "{line}");
}

fn report_unreadable(store: &Store) -> Result<ExitCode, String> {
    let mut code = ExitCode::SUCCESS;
    for (id, loaded) in store.load_all().map_err(text)? {
        if let Err(e) = loaded {
            let file = store.file(&id);
            let message = one_line(&e.to_string());
            complain(&format!("Couldn't load {}: {message}", file.display()));
            code = ExitCode::FAILURE;
        }
    }
    Ok(code)
}

// The system folders are only looked at when needed, as finding them writes a test file.
fn paths() -> Result<Paths, String> {
    let (data, apps) = (folder("ISLND_DATA")?, folder("ISLND_APPS")?);
    Ok(match (data, apps) {
        (Some(data), Some(apps)) => Paths { data, apps },
        (data, apps) => {
            let system = Paths::system();
            Paths {
                data: data.unwrap_or(system.data),
                apps: apps.unwrap_or(system.apps),
            }
        }
    })
}

fn folder(variable: &str) -> Result<Option<PathBuf>, String> {
    match env::var_os(variable).map(PathBuf::from) {
        Some(path) if !path.is_absolute() => Err(format!("{variable} must be an absolute path.")),
        path => Ok(path),
    }
}

fn template() -> Result<Template, String> {
    let dir = match env::var_os("ISLND_TEMPLATE") {
        Some(dir) => PathBuf::from(dir),
        None => env::current_exe().map_err(text)?.with_file_name("template"),
    };
    let file = dir.join("version");
    let version = fs::read_to_string(&file)
        .map_err(|e| format!("Couldn't read {}: {e}", file.display()))?
        .trim()
        .to_owned();
    if version.is_empty() || version.contains('\n') {
        return Err(format!("{} must hold one version.", file.display()));
    }
    Ok(Template {
        runtime: dir.join("islnd-runtime"),
        presets: dir.join("presets"),
        version,
        hash: Template::hash_in(&dir),
        macos: macos_major(),
    })
}

fn text(e: impl Into<Error>) -> String {
    e.into().to_string()
}

fn one_line(message: &str) -> String {
    message.lines().collect::<Vec<_>>().join(" ")
}
