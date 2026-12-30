use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use islnd_app::{COMMANDS, ErrorCode, Failure, Maker, Setup, System, builder, context, wakes};
use islnd_core::{
    AppId, Current, Detected, Error, Filters, Paths, Running, SessionState, SiteData, Trash, known,
    lock_app,
};
use islnd_site::{ImageKind, SiteIcon, SiteInfo};
use serde_json::{Value, json};
use tauri::{
    Listener, WebviewWindow, WebviewWindowBuilder,
    ipc::{CallbackFn, InvokeBody},
    test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder},
    webview::InvokeRequest,
};
use tempfile::TempDir;
use url::Url;

const DEFAULT_SIZES: [u32; 6] = [32, 64, 128, 256, 512, 1024];

#[derive(Default)]
struct Mac {
    open: Mutex<HashSet<String>>,
    refuses_to_quit: AtomicBool,
    cannot_open: AtomicBool,
    asked_to_quit: Mutex<Vec<String>>,
    opened: Mutex<Vec<PathBuf>>,
    picture: Mutex<Option<PathBuf>>,
    drawn: Mutex<Vec<u8>>,
    settings: Mutex<Vec<String>>,
    cannot_open_settings: AtomicBool,
    trash: PathBuf,
    trashed: AtomicU32,
    look_ups: AtomicU32,
    stopped: AtomicU32,
    // Makes a change take long enough to meet another one.
    slow: AtomicU64,
    checks: AtomicU32,
    panel_stays: AtomicBool,
    panels: AtomicU32,
}

struct Fake(Arc<Mac>);

impl Running for Fake {
    fn is_running(&self, bundle_id: &str, _: &Path) -> bool {
        self.0.checks.fetch_add(1, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(self.0.slow.load(Ordering::SeqCst)));
        self.0.open.lock().unwrap().contains(bundle_id)
    }
}

impl Trash for Fake {
    fn trash(&self, path: &Path) -> Result<(), Error> {
        let n = self.0.trashed.fetch_add(1, Ordering::SeqCst);
        fs::rename(path, self.0.trash.join(n.to_string()))?;
        Ok(())
    }
}

impl System for Fake {
    fn open(&self, app: &Path) -> bool {
        self.0.opened.lock().unwrap().push(app.to_owned());
        !self.0.cannot_open.load(Ordering::SeqCst)
    }

    fn is_open(&self, bundle_id: &str) -> bool {
        self.0.open.lock().unwrap().contains(bundle_id)
    }

    fn ask_to_quit(&self, bundle_id: &str) {
        self.0.asked_to_quit.lock().unwrap().push(bundle_id.into());
        if !self.0.refuses_to_quit.load(Ordering::SeqCst) {
            self.0.open.lock().unwrap().remove(bundle_id);
        }
    }

    fn open_settings(&self, address: &str) -> bool {
        self.0.settings.lock().unwrap().push(address.into());
        !self.0.cannot_open_settings.load(Ordering::SeqCst)
    }

    // A host that starts with "slow" answers only once it is told to stop.
    fn look_up(&self, url: &Url, stop: &AtomicBool) -> SiteInfo {
        self.0.look_ups.fetch_add(1, Ordering::SeqCst);
        if url.host_str().is_some_and(|host| host.starts_with("slow")) {
            let until = Instant::now() + Duration::from_secs(10);
            while !stop.load(Ordering::SeqCst) && Instant::now() < until {
                thread::sleep(Duration::from_millis(5));
            }
            self.0.stopped.fetch_add(1, Ordering::SeqCst);
        }
        SiteInfo {
            name: Some("Example".into()),
            icon: Some(SiteIcon {
                bytes: vec![0],
                kind: match url.host_str() {
                    Some("svg.example.com") => ImageKind::Svg,
                    Some("ico.example.com") => ImageKind::Ico,
                    _ => ImageKind::Png,
                },
                pixels: None,
            }),
            unreached: url.host_str() == Some("away.example.com"),
        }
    }

    // An SVG with nothing inside can't be drawn.
    fn draw_picture(&self, svg: &[u8]) -> Result<Vec<u8>, Failure> {
        *self.0.drawn.lock().unwrap() = svg.to_owned();
        if svg.ends_with(b"<svg/>") {
            return Err(ErrorCode::PictureUnsupported.into());
        }
        Ok(png(824))
    }

    fn choose_picture(&self) -> Option<PathBuf> {
        self.0.panels.fetch_add(1, Ordering::SeqCst);
        until(|| !self.0.panel_stays.load(Ordering::SeqCst));
        self.0.picture.lock().unwrap().clone()
    }
}

fn until(done: impl Fn() -> bool) {
    let limit = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < limit, "waited too long");
        thread::sleep(Duration::from_millis(2));
    }
}

struct Fixture {
    dir: TempDir,
    mac: Arc<Mac>,
    maker: Arc<Maker>,
    window: WebviewWindow<MockRuntime>,
    app: tauri::App<MockRuntime>,
}

fn png(pixels: u32) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = [pixels.to_be_bytes(), pixels.to_be_bytes()].concat();
    header.extend([8, 6, 0, 0, 0]);
    for (kind, body) in [
        (b"IHDR", header),
        (b"IDAT", pixels.to_be_bytes().to_vec()),
        (b"IEND", Vec::new()),
    ] {
        png.extend((body.len() as u32).to_be_bytes());
        png.extend(kind);
        png.extend(body);
        png.extend([0; 4]);
    }
    png
}

fn preset_icns() -> Vec<u8> {
    let image = png(256);
    let mut icns = b"icns".to_vec();
    icns.extend((image.len() as u32 + 16).to_be_bytes());
    icns.extend(b"ic08");
    icns.extend((image.len() as u32 + 8).to_be_bytes());
    icns.extend(image);
    icns
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let template = dir.path().join("template");
    fs::create_dir_all(template.join("presets")).unwrap();
    fs::copy("/usr/bin/true", template.join("islnd-runtime")).unwrap();
    for name in ["gmail", "docs"] {
        fs::write(template.join(format!("presets/{name}.icns")), preset_icns()).unwrap();
    }
    fs::write(template.join("version"), "1.0.0\n").unwrap();
    let trash = dir.path().join("Trash");
    fs::create_dir(&trash).unwrap();
    let mac = Arc::new(Mac {
        trash,
        ..Mac::default()
    });
    let setup = Setup {
        paths: Paths {
            data: dir.path().join("data"),
            apps: dir.path().join("Applications"),
        },
        data: SiteData {
            library: dir.path().join("Library"),
            temporary: dir.path().join("C"),
        },
        template,
        macos: 26,
        quit_wait: Duration::from_millis(200),
    };
    let maker = Arc::new(Maker::new(setup, Box::new(Fake(mac.clone()))));
    let app = builder(mock_builder())
        .manage(maker.clone())
        .build(context())
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    Fixture {
        dir,
        mac,
        maker,
        window,
        app,
    }
}

fn request(
    window: &WebviewWindow<MockRuntime>,
    command: &str,
    args: Value,
) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: command.into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "tauri://localhost".parse().unwrap(),
        body: InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(window, request).map(|body| body.deserialize().unwrap())
}

impl Fixture {
    fn invoke(&self, command: &str, args: Value) -> Result<Value, Value> {
        request(&self.window, command, args)
    }

    fn ok(&self, command: &str, args: Value) -> Value {
        self.invoke(command, args)
            .unwrap_or_else(|e| panic!("{command} failed: {e}"))
    }

    fn code(&self, command: &str, args: Value) -> String {
        let error = self.invoke(command, args).expect_err(command);
        error["code"]
            .as_str()
            .unwrap_or_else(|| panic!("{command} gave no code: {error}"))
            .to_owned()
    }

    fn apps(&self) -> Vec<Value> {
        self.ok("list_apps", json!({}))["apps"]
            .as_array()
            .unwrap()
            .clone()
    }

    fn make(&self, name: &str) -> String {
        let made = self.ok("make_app", json!({ "draft": draft(name, name) }));
        made["id"].as_str().unwrap().to_owned()
    }

    fn bundle(&self, name: &str) -> PathBuf {
        self.dir.path().join(format!("Applications/{name}.app"))
    }

    fn record(&self, id: &str) -> PathBuf {
        self.dir.path().join(format!("data/apps/{id}.json"))
    }

    fn open_now(&self, id: &str) {
        let bundle_id = format!("com.thomasguillot.islnd.site.{id}");
        self.mac.open.lock().unwrap().insert(bundle_id);
    }

    fn turn(&self, id: &str) -> fs::File {
        lock_app(&AppId::parse(id).unwrap(), &self.paths()).unwrap()
    }

    fn paths(&self) -> Paths {
        Paths {
            data: self.dir.path().join("data"),
            apps: self.dir.path().join("Applications"),
        }
    }

    // What the app itself writes while it runs.
    fn state(&self, id: &str, state: SessionState) {
        let id = AppId::parse(id).unwrap();
        state.save(&self.paths(), &id).unwrap();
    }

    fn asked(&self, id: &str) -> u64 {
        let record = fs::read(self.record(id)).unwrap();
        let record: Value = serde_json::from_slice(&record).unwrap();
        record["blocking_asked"].as_u64().unwrap()
    }

    fn info(&self, name: &str) -> String {
        fs::read_to_string(self.bundle(name).join("Contents/Info.plist")).unwrap()
    }
}

fn draft(token: &str, name: &str) -> Value {
    json!({
        "token": token,
        "name": name,
        "url": "mail.google.com",
        "icon": { "preset": "gmail" },
        "toolbar": true,
        "tabs": true,
        "notifications": false,
        "unreadCount": false,
        "blocking": true,
        "rejectCookies": true,
        "iconDesign": null,
    })
}

fn images(sizes: &[u32]) -> Value {
    let png: Vec<_> = sizes
        .iter()
        .map(|&size| STANDARD.encode(png(size)))
        .collect();
    json!({ "set": "default", "png": png })
}

fn with(mut draft: Value, key: &str, value: Value) -> Value {
    draft[key] = value;
    draft
}

fn data_url_bytes(url: &Value) -> Vec<u8> {
    let url = url.as_str().unwrap();
    STANDARD.decode(url.split_once(',').unwrap().1).unwrap()
}

#[test]
fn an_empty_list_says_which_icons_to_draw() {
    let f = fixture();
    assert_eq!(
        f.ok("list_apps", json!({})),
        json!({
            "iconSet": "default",
            "apps": [],
            "blockLists": { "updated": null, "failing": false },
        })
    );
}

#[test]
fn the_list_says_when_the_block_lists_were_updated() {
    const DAY: u64 = 24 * 60 * 60;
    let f = fixture();
    let lists = || f.ok("list_apps", json!({}))["blockLists"].clone();
    assert_eq!(lists(), json!({ "updated": null, "failing": false }));

    let filters = Filters::new(&f.paths());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let updated = |checked| {
        let current = Current {
            schema: 1,
            checked,
            lists: vec!["easylist-1-a".into()],
            hashes: Default::default(),
        };
        filters.save(&current).unwrap();
        filters.note_try(checked).unwrap();
    };
    updated(now - 2 * DAY);
    assert_eq!(
        lists(),
        json!({ "updated": now - 2 * DAY, "failing": false })
    );
    // A try that didn't work, not long after one that did.
    filters.note_try(now).unwrap();
    assert_eq!(lists()["failing"], false);

    updated(now - 22 * DAY);
    // Nothing was tried since, as no app blocked anything.
    assert_eq!(lists()["failing"], false);
    filters.note_try(now).unwrap();
    assert_eq!(
        lists(),
        json!({ "updated": now - 22 * DAY, "failing": true })
    );
}

#[test]
fn a_made_app_is_listed() {
    let f = fixture();
    let id = f.make("Mail");

    assert!(f.bundle("Mail").is_dir());
    let apps = f.apps();
    assert_eq!(apps.len(), 1);
    let app = &apps[0];
    assert_eq!(app["id"], id.as_str());
    assert_eq!(app["name"], "Mail");
    assert_eq!(app["url"], "https://mail.google.com/");
    assert_eq!(app["status"], "ok");
    assert_eq!(app["open"], false);
    assert_eq!(app["lastOpened"], Value::Null);
    assert_eq!(app["toolbar"], true);
    assert_eq!(app["waitingForUpdate"], false);
    assert!(
        app["icon"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    assert_eq!(data_url_bytes(&app["icon"]), png(256));
}

#[test]
fn a_listed_app_shows_whether_it_is_open_and_when_it_was_last() {
    let f = fixture();
    let id = f.make("Mail");
    f.open_now(&id);
    let state = f.dir.path().join(format!("data/state/{id}.json"));
    fs::create_dir_all(state.parent().unwrap()).unwrap();
    fs::write(&state, r#"{"schema":1,"last_opened":1234}"#).unwrap();

    let app = &f.apps()[0];
    assert_eq!(app["open"], true);
    assert_eq!(app["lastOpened"], 1234);
}

#[test]
fn drawn_icons_are_packed_and_their_design_kept() {
    let f = fixture();
    let design = json!({ "kind": "letter", "letter": "M" });
    let drawn = with(draft("t", "Mail"), "icon", images(&DEFAULT_SIZES));
    let drawn = with(drawn, "iconDesign", design.clone());
    let made = f.ok("make_app", json!({ "draft": drawn }));

    assert_eq!(data_url_bytes(&made["icon"]), png(512));
    let details = f.ok("app_details", json!({ "id": made["id"] }));
    assert_eq!(details["iconDesign"], design);
    assert_eq!(details["preset"], Value::Null);
    assert_eq!(details["dataSize"], 0);
    assert_eq!(details["app"]["name"], "Mail");
}

#[test]
fn a_new_color_alone_draws_the_icon_again_and_is_kept() {
    let f = fixture();
    let drawn = |color: &str, icon: Value| {
        let design = json!({ "kind": "letter", "letter": "M", "color": color });
        with(with(draft("t", "Mail"), "icon", icon), "iconDesign", design)
    };
    let made = f.ok(
        "make_app",
        json!({ "draft": drawn("blue", images(&DEFAULT_SIZES)) }),
    );
    let mut icon = images(&DEFAULT_SIZES);
    let mut other = png(512);
    let data = other.windows(4).position(|w| w == b"IDAT").unwrap() + 4;
    other[data] = 9;
    icon["png"][4] = STANDARD.encode(&other).into();

    f.ok(
        "change_app",
        json!({ "id": made["id"], "draft": drawn("#7a1fa2", icon) }),
    );

    let details = f.ok("app_details", json!({ "id": made["id"] }));
    assert_eq!(details["iconDesign"]["color"], "#7a1fa2");
    assert_eq!(data_url_bytes(&details["app"]["icon"]), other);
}

#[test]
fn a_color_that_could_get_into_the_drawing_is_refused() {
    let f = fixture();
    let drawn = |color: &str| {
        let drawn = with(draft("t", "Mail"), "icon", images(&DEFAULT_SIZES));
        with(drawn, "iconDesign", json!({ "color": color }))
    };
    let hostile = "#123456\"/><script>";
    assert_eq!(
        f.code("make_app", json!({ "draft": drawn(hostile) })),
        "design_invalid"
    );
    assert!(f.apps().is_empty());

    let id = f.ok("make_app", json!({ "draft": drawn("#123456") }))["id"].clone();
    assert_eq!(
        f.code("change_app", json!({ "id": id, "draft": drawn("#fff") })),
        "design_invalid"
    );
    let details = f.ok("app_details", json!({ "id": id }));
    assert_eq!(details["iconDesign"]["color"], "#123456");
}

#[test]
fn icons_that_do_not_fit_this_mac_are_refused() {
    let f = fixture();
    let heavy = {
        let mut icon = images(&DEFAULT_SIZES);
        let mut big = png(32);
        big.resize(8 * 1024 * 1024, 0);
        icon["png"][0] = STANDARD.encode(big).into();
        icon
    };
    let other_set = with(
        images(&[16, 32, 64, 128, 256, 512, 1024]),
        "set",
        "classic".into(),
    );
    for icon in [
        images(&DEFAULT_SIZES[1..]),
        images(&[32, 32, 128, 256, 512, 1024]),
        images(&[16, 64, 128, 256, 512, 1024]),
        json!({ "set": "default", "png": vec!["not base64!"; 6] }),
        other_set,
        heavy,
    ] {
        let bad = with(draft("t", "Mail"), "icon", icon);
        assert_eq!(f.code("make_app", json!({ "draft": bad })), "icon_invalid");
    }
    assert!(f.apps().is_empty());
}

#[test]
fn a_draft_that_cannot_be_used_says_why() {
    let f = fixture();
    let cases = [
        ("name", json!("a/b"), "name_invalid"),
        ("url", json!("ftp://example.com"), "address_invalid"),
        ("icon", json!("keep"), "invalid_request"),
        ("icon", json!({ "preset": "nothing" }), "invalid_request"),
        ("token", json!(""), "invalid_request"),
    ];
    for (key, value, code) in cases {
        let bad = with(draft("t", "Mail"), key, value);
        assert_eq!(f.code("make_app", json!({ "draft": bad })), code, "{key}");
    }
    let large = with(draft("t", "Mail"), "icon", images(&DEFAULT_SIZES));
    let large = with(large, "iconDesign", json!({ "x": "x".repeat(5000) }));
    assert_eq!(
        f.code("make_app", json!({ "draft": large })),
        "design_too_large"
    );
    assert!(f.apps().is_empty());
}

#[test]
fn a_taken_name_is_refused_and_the_same_sheet_can_try_again() {
    let f = fixture();
    f.make("Mail");
    let again = json!({ "draft": draft("second", "Mail") });
    assert_eq!(f.code("make_app", again), "name_taken");

    f.ok("make_app", json!({ "draft": draft("second", "Work") }));
    assert_eq!(f.apps().len(), 2);
}

#[test]
fn the_same_token_makes_one_app() {
    let f = fixture();
    let first = f.ok("make_app", json!({ "draft": draft("t", "Mail") }));
    let second = f.ok("make_app", json!({ "draft": draft("t", "Work") }));
    assert_eq!(first["id"], second["id"]);
    assert_eq!(second["name"], "Mail");
    assert_eq!(f.apps().len(), 1);
}

#[test]
fn the_same_token_sent_twice_at_once_makes_one_app() {
    let f = fixture();
    thread::scope(|scope| {
        let windows = [f.window.clone(), f.window.clone()];
        let made = windows.map(|window| {
            scope.spawn(move || {
                request(&window, "make_app", json!({ "draft": draft("t", "Mail") })).unwrap()
            })
        });
        let [a, b] = made.map(|thread| thread.join().unwrap());
        assert_eq!(a["id"], b["id"]);
    });
    assert_eq!(f.apps().len(), 1);
}

#[test]
fn a_missing_app_is_listed_as_missing_and_keeps_its_record() {
    let f = fixture();
    let id = f.make("Mail");
    fs::remove_dir_all(f.bundle("Mail")).unwrap();

    let app = &f.apps()[0];
    assert_eq!(app["status"], "missing");
    assert_eq!(app["name"], "Mail");
    assert!(app["icon"].is_string());
    assert!(f.record(&id).is_file());
}

#[test]
fn a_damaged_record_is_listed_as_damaged() {
    let f = fixture();
    let id = f.make("Mail");
    f.make("Work");
    fs::write(f.record(&id), "{").unwrap();

    let apps = f.apps();
    assert_eq!(apps.len(), 2);
    assert_eq!(apps[1]["id"], id.as_str());
    assert_eq!(apps[1]["status"], "damaged");
    assert_eq!(apps[1]["name"], Value::Null);
    for command in ["open_app", "app_details"] {
        assert_eq!(f.code(command, json!({ "id": id })), "app_damaged");
    }
}

#[test]
fn an_app_from_a_newer_islnd_keeps_its_name_and_still_opens() {
    let f = fixture();
    let id = f.make("Mail");
    f.make("Work");
    let record = fs::read_to_string(f.record(&id)).unwrap();
    let record = record.replace("\"schema\": 1", "\"schema\": 2");
    let record = record.replace("\"url\":", "\"address\":");
    fs::write(f.record(&id), &record).unwrap();

    let app = &f.apps()[0];
    assert_eq!(app["id"], id.as_str());
    assert_eq!(app["status"], "newer");
    assert_eq!(app["name"], "Mail");
    assert_eq!(app["url"], Value::Null);
    assert!(app["icon"].is_string());

    f.ok("open_app", json!({ "id": id }));
    assert_eq!(*f.mac.opened.lock().unwrap(), [f.bundle("Mail")]);
    let change = with(draft("t3", "Mine"), "icon", json!("keep"));
    let change = json!({ "id": id, "draft": change });
    assert_eq!(f.code("change_app", change), "app_newer");
    for command in ["app_details", "repair_app"] {
        assert_eq!(f.code(command, json!({ "id": id })), "app_newer");
    }
    assert_eq!(fs::read_to_string(f.record(&id)).unwrap(), record);
}

#[test]
fn an_app_can_be_changed() {
    let f = fixture();
    let id = f.make("Mail");
    let change = with(draft("t2", "Work mail"), "icon", json!("keep"));
    let change = with(change, "toolbar", false.into());
    let changed = f.ok("change_app", json!({ "id": id, "draft": change }));

    assert_eq!(changed["id"], id.as_str());
    assert_eq!(changed["name"], "Work mail");
    assert_eq!(changed["toolbar"], false);
    assert!(f.bundle("Work mail").is_dir());
    assert!(!f.bundle("Mail").exists());
}

#[test]
fn keeping_a_drawn_icon_keeps_its_design() {
    let f = fixture();
    let design = json!({ "kind": "letter" });
    let drawn = with(draft("t", "Mail"), "icon", images(&DEFAULT_SIZES));
    let drawn = with(drawn, "iconDesign", design.clone());
    let id = f.ok("make_app", json!({ "draft": drawn }))["id"].clone();

    let change = with(draft("t", "Work"), "icon", json!("keep"));
    f.ok("change_app", json!({ "id": id, "draft": change }));

    let details = f.ok("app_details", json!({ "id": id }));
    assert_eq!(details["iconDesign"], design);
    assert_eq!(data_url_bytes(&details["app"]["icon"]), png(512));
}

#[test]
fn a_new_icon_replaces_the_one_listed_before() {
    let f = fixture();
    let id = f.make("Mail");
    let before = f.apps()[0]["icon"].clone();
    let mut icon = images(&DEFAULT_SIZES);
    let mut other = png(512);
    let data = other.windows(4).position(|w| w == b"IDAT").unwrap() + 4;
    other[data] = 9;
    icon["png"][4] = STANDARD.encode(&other).into();
    let change = with(draft("t", "Mail"), "icon", icon);

    let changed = f.ok("change_app", json!({ "id": id, "draft": change }));

    assert_ne!(changed["icon"], before);
    assert_eq!(data_url_bytes(&f.apps()[0]["icon"]), other);
}

#[test]
fn the_switches_and_address_of_an_open_app_are_saved_at_once() {
    let f = fixture();
    let id = f.make("Mail");
    f.open_now(&id);
    let built = f.info("Mail");
    let change = with(draft("t", "Mail"), "icon", json!("keep"));
    let change = with(change, "url", "example.com".into());
    let mut change = with(change, "toolbar", false.into());
    for key in [
        "tabs",
        "notifications",
        "unreadCount",
        "blocking",
        "rejectCookies",
    ] {
        change[key] = matches!(key, "notifications" | "unreadCount").into();
    }

    let changed = f.ok("change_app", json!({ "id": id, "draft": change }));

    assert_eq!(changed["open"], true);
    let app = &f.apps()[0];
    assert_eq!(app["url"], "https://example.com/");
    assert_eq!(app["toolbar"], false);
    assert_eq!(app["tabs"], false);
    assert_eq!(app["notifications"], true);
    assert_eq!(app["unreadCount"], true);
    assert_eq!(app["blocking"], false);
    assert_eq!(app["rejectCookies"], false);
    assert_eq!(f.info("Mail"), built);
}

#[test]
fn the_name_and_icon_of_an_open_app_are_not_changed_and_nothing_else_is_saved() {
    let f = fixture();
    let id = f.make("Mail");
    f.open_now(&id);
    let both = with(draft("t", "Mail"), "toolbar", false.into());
    for change in [
        with(
            with(both.clone(), "icon", json!("keep")),
            "name",
            "Work".into(),
        ),
        with(both.clone(), "icon", json!({ "preset": "docs" })),
        with(both, "icon", images(&DEFAULT_SIZES)),
    ] {
        let args = json!({ "id": id, "draft": change });
        assert_eq!(f.code("change_app", args), "app_open");
    }
    assert_eq!(f.apps()[0]["name"], "Mail");
    assert_eq!(f.apps()[0]["toolbar"], true);
}

#[test]
fn a_missing_app_stays_missing_when_its_settings_are_saved() {
    let f = fixture();
    let id = f.make("Mail");
    fs::remove_dir_all(f.bundle("Mail")).unwrap();
    let change = with(draft("t", "Mail"), "toolbar", false.into());

    let changed = f.ok("change_app", json!({ "id": id, "draft": change }));

    assert_eq!(changed["status"], "missing");
    assert_eq!(changed["toolbar"], false);
    assert!(!f.bundle("Mail").exists());
}

#[test]
fn a_missing_or_unknown_app_is_not_changed() {
    let f = fixture();
    let id = f.make("Mail");
    fs::remove_dir_all(f.bundle("Mail")).unwrap();
    for id in [id.as_str(), "aaaaaaaa", "../../etc"] {
        let args = json!({ "id": id, "draft": draft("t", "Work") });
        assert_eq!(f.code("change_app", args), "app_not_found", "{id}");
    }
}

#[test]
fn a_missing_app_is_repaired_on_request_with_the_same_id() {
    let f = fixture();
    let id = f.make("Mail");
    fs::remove_dir_all(f.bundle("Mail")).unwrap();
    assert_eq!(f.maker.refresh_all(), Default::default());
    assert!(!f.bundle("Mail").exists());

    let repaired = f.ok("repair_app", json!({ "id": id }));

    assert_eq!(repaired["id"], id.as_str());
    assert_eq!(repaired["status"], "ok");
    assert!(f.info("Mail").contains(&id));
}

#[test]
fn what_cannot_be_repaired_says_why() {
    let f = fixture();
    let id = f.make("Mail");
    f.open_now(&id);
    assert_eq!(f.code("repair_app", json!({ "id": id })), "app_open");
    f.mac.open.lock().unwrap().clear();

    fs::remove_file(f.bundle("Mail").join("Contents/Info.plist")).unwrap();
    fs::remove_file(f.dir.path().join(format!("data/installed/{id}.json"))).unwrap();
    assert_eq!(f.apps()[0]["status"], "missing");
    assert_eq!(
        f.code("repair_app", json!({ "id": id })),
        "app_unidentified"
    );
    assert!(f.bundle("Mail").is_dir());

    fs::write(f.record(&id), "{").unwrap();
    assert_eq!(f.code("repair_app", json!({ "id": id })), "app_damaged");
    let unknown = json!({ "id": "aaaaaaaa" });
    assert_eq!(f.code("repair_app", unknown), "app_not_found");

    f.ok("delete_app", json!({ "id": id, "removeDataAnyway": true }));
    assert!(f.apps().is_empty());
}

#[test]
fn a_broken_app_says_so_and_repair_moves_it_to_the_trash() {
    for part in [
        "Contents/MacOS/islnd-runtime",
        "Contents/Resources/icon.icns",
        "Contents/Info.plist",
    ] {
        let f = fixture();
        let id = f.make("Mail");
        fs::write(f.bundle("Mail").join(part), "").unwrap();

        let app = &f.apps()[0];
        assert_eq!(app["status"], "broken", "{part}");
        assert_eq!(data_url_bytes(&app["icon"]), png(256));
        assert_eq!(f.code("open_app", json!({ "id": id })), "app_broken");
        assert_eq!(f.mac.trashed.load(Ordering::SeqCst), 0);

        let repaired = f.ok("repair_app", json!({ "id": id }));

        assert_eq!(repaired["status"], "ok");
        assert_eq!(f.mac.trashed.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn a_broken_app_is_deleted_to_the_trash() {
    let f = fixture();
    let id = f.make("Mail");
    fs::write(f.bundle("Mail").join("Contents/Info.plist"), "").unwrap();

    let deleted = f.ok("delete_app", json!({ "id": id, "removeDataAnyway": false }));

    assert_eq!(deleted, json!({ "leftovers": [] }));
    assert!(!f.bundle("Mail").exists());
    assert_eq!(f.mac.trashed.load(Ordering::SeqCst), 1);
}

#[test]
fn an_app_a_crash_left_without_a_record_can_only_be_deleted() {
    let f = fixture();
    let id = f.make("Mail");
    fs::remove_file(f.record(&id)).unwrap();

    let app = &f.apps()[0];
    assert_eq!(app["status"], "unknown");
    assert_eq!(app["id"], id.as_str());
    assert_eq!(app["name"], "Mail");
    assert_eq!(app["url"], Value::Null);
    for command in ["repair_app", "open_app", "app_details"] {
        assert_eq!(f.code(command, json!({ "id": id })), "app_not_found");
    }

    f.ok("delete_app", json!({ "id": id, "removeDataAnyway": false }));
    assert!(f.apps().is_empty());
    assert!(!f.bundle("Mail").exists());
}

#[test]
fn changes_that_overlap_both_hold() {
    for delay in [5, 10, 20, 30] {
        let f = fixture();
        let id = f.make("Mail");
        f.mac.slow.store(100, Ordering::SeqCst);
        let design = json!({ "kind": "letter" });
        let icon = with(draft("a", "Mail"), "icon", images(&DEFAULT_SIZES));
        let icon = with(icon, "iconDesign", design.clone());
        let switch = with(draft("b", "Mail"), "icon", json!("keep"));
        let switch = with(switch, "toolbar", false.into());

        thread::scope(|scope| {
            let send = |draft: Value| {
                let (window, id) = (f.window.clone(), id.clone());
                scope.spawn(move || {
                    request(&window, "change_app", json!({ "id": id, "draft": draft })).unwrap();
                });
            };
            send(icon);
            // The first is under way once it asks whether the app is open.
            until(|| f.mac.checks.load(Ordering::SeqCst) > 0);
            thread::sleep(Duration::from_millis(delay));
            send(switch);
        });

        let details = f.ok("app_details", json!({ "id": id }));
        assert_eq!(details["preset"], Value::Null, "{delay} ms");
        assert_eq!(details["iconDesign"], design, "{delay} ms");
        assert_eq!(details["app"]["toolbar"], false, "{delay} ms");
    }
}

#[test]
fn a_change_to_an_app_deleted_meanwhile_says_it_is_not_found() {
    let f = fixture();
    let id = f.make("Mail");
    let turn = f.turn(&id);
    thread::scope(|scope| {
        let (maker, asked) = (f.maker.clone(), id.clone());
        let change = scope.spawn(move || {
            let draft = with(draft("t", "Work"), "icon", json!("keep"));
            maker.change(&asked, &serde_json::from_value(draft).unwrap())
        });
        thread::sleep(Duration::from_millis(200));
        fs::remove_file(f.record(&id)).unwrap();
        drop(turn);
        let failure = serde_json::to_value(change.join().unwrap().unwrap_err()).unwrap();
        assert_eq!(failure["code"], "app_not_found");
    });
}

#[test]
fn opening_waits_for_a_change_to_end() {
    let f = fixture();
    let id = f.make("Mail");
    let turn = f.turn(&id);
    thread::scope(|scope| {
        let (window, asked) = (f.window.clone(), id.clone());
        let open = scope.spawn(move || request(&window, "open_app", json!({ "id": asked })));
        thread::sleep(Duration::from_millis(200));
        assert!(f.mac.opened.lock().unwrap().is_empty());
        drop(turn);
        open.join().unwrap().unwrap();
    });
    assert_eq!(f.mac.opened.lock().unwrap().len(), 1);
}

#[test]
fn a_used_token_gives_the_app_as_it_is_now_until_it_is_deleted() {
    let f = fixture();
    let first = f.ok("make_app", json!({ "draft": draft("t", "Mail") }));
    let change = with(draft("x", "Post"), "icon", json!("keep"));
    f.ok("change_app", json!({ "id": first["id"], "draft": change }));

    let again = f.ok("make_app", json!({ "draft": draft("t", "Mail") }));
    assert_eq!(again["id"], first["id"]);
    assert_eq!(again["name"], "Post");

    f.ok(
        "delete_app",
        json!({ "id": first["id"], "removeDataAnyway": false }),
    );
    let new = f.ok("make_app", json!({ "draft": draft("t", "Mail") }));
    assert_ne!(new["id"], first["id"]);
}

#[test]
fn only_one_picture_panel_is_shown() {
    let f = fixture();
    f.mac.panel_stays.store(true, Ordering::SeqCst);
    thread::scope(|scope| {
        let window = f.window.clone();
        let first = scope.spawn(move || request(&window, "choose_picture", json!({})));
        until(|| f.mac.panels.load(Ordering::SeqCst) == 1);
        let second = f.code("choose_picture", json!({}));
        f.mac.panel_stays.store(false, Ordering::SeqCst);
        assert_eq!(second, "busy");
        assert_eq!(first.join().unwrap().unwrap(), Value::Null);
    });
    assert_eq!(f.mac.panels.load(Ordering::SeqCst), 1);
    f.ok("choose_picture", json!({}));
}

#[test]
fn quitting_can_wait_for_the_change_under_way() {
    let f = fixture();
    let id = f.make("Mail");
    f.mac.slow.store(150, Ordering::SeqCst);
    thread::scope(|scope| {
        let (window, asked) = (f.window.clone(), id.clone());
        scope.spawn(move || {
            let change = with(draft("t", "Work"), "icon", json!("keep"));
            request(
                &window,
                "change_app",
                json!({ "id": asked, "draft": change }),
            )
            .unwrap();
        });
        thread::sleep(Duration::from_millis(50));
        assert!(!f.maker.stop_changes(Duration::from_millis(10)));
        assert!(f.maker.stop_changes(Duration::from_secs(15)));
        assert!(f.bundle("Work").is_dir());
    });
}

#[test]
fn quitting_stops_a_series_of_updates_after_the_one_under_way() {
    let f = fixture();
    for name in ["Docs", "Mail", "Work"] {
        f.make(name);
    }
    fs::write(f.dir.path().join("template/version"), "2.0.0").unwrap();
    f.mac.slow.store(150, Ordering::SeqCst);
    thread::scope(|scope| {
        let maker = f.maker.clone();
        let refresh = scope.spawn(move || maker.refresh_all());
        until(|| f.mac.checks.load(Ordering::SeqCst) > 0);

        assert!(f.maker.stop_changes(Duration::from_secs(15)));

        let report = refresh.join().unwrap();
        assert_eq!((report.updated, report.waiting, report.failed), (1, 0, 0));
    });
    let updated = ["Docs", "Mail", "Work"]
        .iter()
        .filter(|name| f.info(name).contains("2.0.0"))
        .count();
    assert_eq!(updated, 1);
}

#[test]
fn no_change_starts_once_quitting_has() {
    let f = fixture();
    let id = waiting(&f);
    f.mac.open.lock().unwrap().clear();
    assert!(f.maker.stop_changes(Duration::ZERO));

    assert_eq!(f.maker.app_quit(&bundle_id(&id)), None);
    let keep = with(draft("t", "Work"), "icon", json!("keep"));
    let refused = [
        ("make_app", json!({ "draft": draft("new", "New") })),
        ("change_app", json!({ "id": id, "draft": keep })),
        ("repair_app", json!({ "id": id })),
        ("delete_app", json!({ "id": id, "removeDataAnyway": false })),
        ("clear_app_data", json!({ "id": id })),
    ];
    for (command, args) in refused {
        assert_eq!(f.code(command, args), "unexpected", "{command}");
    }
    assert!(f.info("Mail").contains("1.0.0"));
    assert!(!f.bundle("New").exists());
}

#[test]
fn a_broken_app_that_does_not_say_which_it_is_cannot_be_renamed() {
    let f = fixture();
    let id = f.make("Mail");
    fs::write(f.bundle("Mail").join("Contents/Info.plist"), "").unwrap();
    let keep = with(draft("t", "Work"), "icon", json!("keep"));

    let args = json!({ "id": id, "draft": keep });

    assert_eq!(f.code("change_app", args), "app_broken");
    assert!(f.bundle("Mail").is_dir());
    assert!(!f.bundle("Work").exists());
}

#[test]
fn starting_clears_builds_that_no_app_will_use() {
    let f = fixture();
    let orphan = f
        .dir
        .path()
        .join("Applications/.islnd-aaaaaaaa-x/build.app");
    fs::create_dir_all(&orphan).unwrap();

    f.maker.refresh_all();

    assert!(!orphan.parent().unwrap().exists());
}

#[test]
fn a_deleted_app_goes_to_the_trash_and_stays_deleted() {
    let f = fixture();
    let id = f.make("Mail");
    let args = json!({ "id": id, "removeDataAnyway": false });

    let deleted = f.ok("delete_app", args.clone());

    assert_eq!(deleted, json!({ "leftovers": [] }));
    assert!(!f.bundle("Mail").exists());
    assert_eq!(f.mac.trashed.load(Ordering::SeqCst), 1);
    assert!(f.apps().is_empty());
    assert_eq!(f.ok("delete_app", args), json!({ "leftovers": [] }));
}

#[test]
fn an_open_app_is_not_deleted() {
    let f = fixture();
    let id = f.make("Mail");
    f.open_now(&id);
    let args = json!({ "id": id, "removeDataAnyway": true });
    assert_eq!(f.code("delete_app", args), "app_open");
    assert!(f.bundle("Mail").is_dir());
}

#[test]
fn deleting_a_missing_app_asks_first() {
    let f = fixture();
    let id = f.make("Mail");
    fs::remove_dir_all(f.bundle("Mail")).unwrap();

    let args = json!({ "id": id, "removeDataAnyway": false });
    assert_eq!(f.code("delete_app", args), "app_not_found");
    assert!(f.record(&id).is_file());

    f.ok("delete_app", json!({ "id": id, "removeDataAnyway": true }));
    assert!(!f.record(&id).exists());
}

#[test]
fn clearing_data_removes_it_unless_the_app_is_open() {
    let f = fixture();
    let id = f.make("Mail");
    let cache = f
        .dir
        .path()
        .join(format!("Library/Caches/com.thomasguillot.islnd.site.{id}"));
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("data"), "12345").unwrap();
    let args = json!({ "id": id });
    assert_eq!(f.ok("app_details", args.clone())["dataSize"], 5);

    f.open_now(&id);
    assert_eq!(f.code("clear_app_data", args.clone()), "app_open");
    assert!(cache.exists());

    f.mac.open.lock().unwrap().clear();
    f.ok("clear_app_data", args);
    assert!(!cache.exists());
    assert_eq!(
        f.code("clear_app_data", json!({ "id": "aaaaaaaa" })),
        "app_not_found"
    );
}

#[test]
fn an_app_is_opened_from_its_bundle() {
    let f = fixture();
    let id = f.make("Mail");
    f.ok("open_app", json!({ "id": id }));
    assert_eq!(*f.mac.opened.lock().unwrap(), [f.bundle("Mail")]);

    f.mac.cannot_open.store(true, Ordering::SeqCst);
    assert_eq!(f.code("open_app", json!({ "id": id })), "open_failed");
}

#[test]
fn only_a_bundle_with_the_right_id_is_opened() {
    let f = fixture();
    let id = f.make("Mail");
    let info = f.info("Mail").replace(&id, "aaaaaaaa");
    fs::write(f.bundle("Mail").join("Contents/Info.plist"), info).unwrap();

    assert_eq!(f.code("open_app", json!({ "id": id })), "app_not_found");
    assert!(f.mac.opened.lock().unwrap().is_empty());
}

#[test]
fn quitting_waits_for_the_app_and_never_forces_it() {
    let f = fixture();
    let id = f.make("Mail");
    let args = json!({ "id": id });
    f.ok("quit_app", args.clone());
    assert!(f.mac.asked_to_quit.lock().unwrap().is_empty());

    f.open_now(&id);
    f.ok("quit_app", args.clone());
    assert_eq!(f.mac.asked_to_quit.lock().unwrap().len(), 1);

    f.open_now(&id);
    f.mac.refuses_to_quit.store(true, Ordering::SeqCst);
    let asked = Instant::now();
    assert_eq!(f.code("quit_app", args), "still_open");
    assert!(asked.elapsed() >= Duration::from_millis(200));
    assert_eq!(f.apps()[0]["open"], true);
}

#[test]
fn a_site_is_looked_up() {
    let f = fixture();
    let site = f.ok("look_up_site", json!({ "url": "example.com" }));
    assert_eq!(
        site,
        json!({
            "url": "https://example.com/",
            "name": "Example",
            "icon": { "dataUrl": "data:image/png;base64,AA==", "kind": "png" },
            "answered": true,
        })
    );
    let away = f.ok("look_up_site", json!({ "url": "away.example.com" }));
    assert_eq!(away["answered"], false);
    // Drawing is done by then, so what the page can't use is never passed on.
    for url in ["svg.example.com", "ico.example.com"] {
        let site = f.ok("look_up_site", json!({ "url": url }));
        assert_eq!(site["icon"], Value::Null, "{url}");
    }
    let bad = json!({ "url": "not an address" });
    assert_eq!(f.code("look_up_site", bad), "address_invalid");
    assert_eq!(f.mac.look_ups.load(Ordering::SeqCst), 4);
}

#[test]
fn a_look_up_is_cancelled_by_the_next_one_and_on_request() {
    let f = fixture();
    let cancels: [(&str, Value); 2] = [
        ("look_up_site", json!({ "url": "example.com" })),
        ("cancel_look_up", json!({})),
    ];
    for (round, (command, args)) in cancels.into_iter().enumerate() {
        thread::scope(|scope| {
            let window = f.window.clone();
            let started = f.mac.look_ups.load(Ordering::SeqCst);
            let slow = scope.spawn(move || {
                request(
                    &window,
                    "look_up_site",
                    json!({ "url": "slow.example.com" }),
                )
            });
            let until = Instant::now() + Duration::from_secs(5);
            while f.mac.look_ups.load(Ordering::SeqCst) == started {
                assert!(Instant::now() < until, "the look up never started");
                thread::yield_now();
            }
            let asked = Instant::now();
            f.ok(command, args);
            let error = slow.join().unwrap().unwrap_err();
            assert_eq!(error["code"], "look_up_cancelled");
            assert!(asked.elapsed() < Duration::from_secs(5));
        });
        assert_eq!(f.mac.stopped.load(Ordering::SeqCst), round as u32 + 1);
    }
}

#[test]
fn a_chosen_picture_comes_back_without_its_path() {
    let f = fixture();
    let choose = |name: &str, bytes: &[u8]| {
        let path = f.dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        *f.mac.picture.lock().unwrap() = Some(path);
        f.invoke("choose_picture", json!({}))
    };

    assert_eq!(f.ok("choose_picture", json!({})), Value::Null);
    let kinds: [&[u8]; 5] = [
        &png(32),
        &[0xFF, 0xD8, 0xFF, 0xE0],
        b"RIFF\0\0\0\0WEBPVP8 ",
        b"<?xml version=\"1.0\"?>\n<svg></svg>",
        b"icns\0\0\0\x08",
    ];
    for bytes in kinds {
        // The name is wrong on purpose: the contents decide.
        let url = choose("picture.gif", bytes).unwrap();
        assert!(url.as_str().unwrap().starts_with("data:image/png;base64,"));
        assert_eq!(data_url_bytes(&url), png(824));
        assert_eq!(*f.mac.drawn.lock().unwrap(), bytes);
    }
    for bytes in [b"GIF89a".as_slice(), b"<html></html>", b"<svg/>"] {
        assert_eq!(
            choose("a.png", bytes).unwrap_err()["code"],
            "picture_unsupported"
        );
    }
    let mut large = png(32);
    large.resize(3 * 1024 * 1024 + 1, 0);
    assert_eq!(
        choose("b.png", &large).unwrap_err()["code"],
        "picture_too_large"
    );
    let mut icon = b"icns".to_vec();
    icon.resize(10 << 20, 0);
    assert!(choose("c.icns", &icon).is_ok());
    icon.push(0);
    assert_eq!(
        choose("c.icns", &icon).unwrap_err()["code"],
        "picture_too_large"
    );

    *f.mac.picture.lock().unwrap() = Some(f.dir.path().to_owned());
    assert_eq!(f.code("choose_picture", json!({})), "picture_unsupported");
}

#[test]
fn an_update_reaches_closed_apps_and_waits_for_open_ones() {
    let f = fixture();
    let open = f.make("Mail");
    f.make("Work");
    let gone = f.make("Gone");
    fs::remove_dir_all(f.bundle("Gone")).unwrap();
    f.open_now(&open);
    assert_eq!(f.maker.refresh_all(), Default::default());

    fs::write(f.dir.path().join("template/version"), "2.0.0").unwrap();
    let report = f.maker.refresh_all();

    assert_eq!((report.updated, report.waiting, report.failed), (1, 1, 0));
    assert!(f.info("Work").contains("2.0.0"));
    assert!(f.info("Mail").contains("1.0.0"));
    let waiting: Vec<_> = f
        .apps()
        .iter()
        .map(|app| (app["id"] == open.as_str(), app["waitingForUpdate"].clone()))
        .collect();
    assert!(waiting.contains(&(true, true.into())));
    assert!(!waiting.contains(&(false, true.into())));
    assert!(f.record(&gone).is_file());
}

#[test]
fn another_program_of_the_same_version_reaches_every_app() {
    let f = fixture();
    let open = f.make("Mail");
    f.make("Work");
    f.open_now(&open);
    let hash = f.dir.path().join("template/runtime-hash");
    fs::write(hash, "b2\n").unwrap();
    let report = f.maker.refresh_all();
    assert_eq!((report.updated, report.waiting, report.failed), (1, 1, 0));

    let change = with(draft("t3", "Mail"), "icon", json!("keep"));
    let change = with(change, "tabs", json!(false));
    let changed = f.ok("change_app", json!({ "id": open, "draft": change }));
    assert_eq!(changed["waitingForUpdate"], true);

    f.mac.open.lock().unwrap().clear();
    let report = f.maker.app_quit(&bundle_id(&open)).unwrap();
    assert_eq!((report.updated, report.waiting), (1, 0));
    assert_eq!(f.maker.refresh_all(), Default::default());
}

#[test]
fn the_first_list_starts_one_update_and_reports_it() {
    let f = fixture();
    f.make("Mail");
    fs::write(f.dir.path().join("template/version"), "2.0.0").unwrap();
    let (heard, events) = std::sync::mpsc::channel();
    f.app.listen_any("apps-refreshed", move |event| {
        let _ = heard.send(serde_json::from_str::<Value>(event.payload()).unwrap());
    });
    assert!(events.recv_timeout(Duration::from_millis(100)).is_err());

    f.apps();
    let report = events.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(report, json!({ "updated": 1, "waiting": 0, "failed": 0 }));

    f.apps();
    assert!(events.recv_timeout(Duration::from_millis(300)).is_err());
}

fn bundle_id(id: &str) -> String {
    format!("com.thomasguillot.islnd.site.{id}")
}

// An app that was open while the others were updated.
fn waiting(f: &Fixture) -> String {
    let id = f.make("Mail");
    f.open_now(&id);
    fs::write(f.dir.path().join("template/version"), "2.0.0").unwrap();
    assert_eq!(f.maker.refresh_all().waiting, 1);
    id
}

#[test]
fn an_app_that_was_open_is_updated_once_it_is_really_gone() {
    let f = fixture();
    let id = waiting(&f);

    // Told that it quit while its process is still there.
    let report = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(60));
            f.mac.open.lock().unwrap().clear();
        });
        f.maker.app_quit(&bundle_id(&id))
    });

    let report = report.unwrap();
    assert_eq!((report.updated, report.waiting, report.failed), (1, 0, 0));
    assert!(f.info("Mail").contains("2.0.0"));
    assert_eq!(f.apps()[0]["waitingForUpdate"], false);
}

#[test]
fn an_app_that_does_not_go_keeps_waiting() {
    let f = fixture();
    let id = waiting(&f);
    let asked = Instant::now();
    let report = f.maker.app_quit(&bundle_id(&id)).unwrap();
    assert_eq!((report.updated, report.waiting, report.failed), (0, 1, 0));
    assert!(asked.elapsed() >= Duration::from_millis(200));
    assert!(f.info("Mail").contains("1.0.0"));
    assert_eq!(f.apps()[0]["waitingForUpdate"], true);
}

#[test]
fn every_quit_of_an_app_is_passed_on_so_that_the_list_can_be_read_again() {
    let f = fixture();
    let id = f.make("Mail");
    let report = f.maker.app_quit(&bundle_id(&id)).unwrap();
    assert_eq!((report.updated, report.waiting, report.failed), (0, 0, 0));
}

#[test]
fn quitting_something_that_isnt_one_of_the_apps_says_nothing() {
    let f = fixture();
    let deleted = f.make("Work");
    f.ok(
        "delete_app",
        json!({ "id": deleted, "removeDataAnyway": false }),
    );
    for id in [bundle_id(&deleted), "com.apple.Safari".into()] {
        assert_eq!(f.maker.app_quit(&id), None, "{id}");
    }
}

#[test]
fn an_app_deleted_while_it_was_quitting_is_not_reported_as_failed() {
    let f = fixture();
    let id = waiting(&f);
    f.mac.open.lock().unwrap().clear();
    let turn = f.turn(&id);
    thread::scope(|scope| {
        let (maker, asked) = (f.maker.clone(), bundle_id(&id));
        let quit = scope.spawn(move || maker.app_quit(&asked));
        thread::sleep(Duration::from_millis(100));
        fs::remove_file(f.record(&id)).unwrap();
        drop(turn);
        assert_eq!(quit.join().unwrap(), None);
    });
}

#[test]
fn a_missing_template_is_reported() {
    let f = fixture();
    fs::remove_file(f.dir.path().join("template/version")).unwrap();
    let args = json!({ "draft": draft("t", "Mail") });
    assert_eq!(f.code("make_app", args), "template_missing");
}

#[test]
fn every_command_is_allowed_and_nothing_else() {
    let f = fixture();
    let refused = |command: &str| {
        let error = f.invoke(command, json!({}));
        error.err().is_some_and(|e| {
            e.as_str()
                .is_some_and(|e| e.contains("not allowed") || e.contains("not found"))
        })
    };
    for command in COMMANDS {
        assert!(!refused(command), "{command}");
    }
    for command in [
        "eval",
        "plugin:app|version",
        "plugin:window|close",
        "plugin:window|set_title",
        "plugin:webview|create_webview_window",
        "plugin:shell|execute",
        "plugin:fs|read_file",
        "plugin:dialog|open",
        "plugin:opener|open_url",
        "plugin:http|fetch",
    ] {
        assert!(
            refused(command),
            "{command}: {:?}",
            f.invoke(command, json!({}))
        );
    }
}

#[test]
fn an_app_blocks_until_it_is_turned_off_in_the_app() {
    let f = fixture();
    let id = f.make("Mail");
    assert_eq!(f.apps()[0]["blocking"], true);

    f.state(
        &id,
        SessionState {
            blocking_refused: Some(0),
            ..SessionState::default()
        },
    );
    assert_eq!(f.apps()[0]["blocking"], false);

    let change = with(draft("t", "Mail"), "icon", json!("keep"));
    let change = with(change, "blocking", false.into());
    let change = with(change, "toolbar", false.into());
    let changed = f.ok("change_app", json!({ "id": id, "draft": change }));
    assert_eq!(changed["blocking"], false);
    assert_eq!(f.asked(&id), 0);

    let change = with(change, "blocking", Value::Null);
    let changed = f.ok("change_app", json!({ "id": id, "draft": change }));
    assert_eq!(changed["blocking"], false);
    assert_eq!(f.asked(&id), 0);

    let change = with(change, "blocking", true.into());
    let changed = f.ok("change_app", json!({ "id": id, "draft": change }));
    assert_eq!(changed["blocking"], true);
    assert_eq!(f.asked(&id), 1);
}

#[test]
fn turning_the_shield_off_in_the_app_leaves_cookie_banners_alone() {
    let f = fixture();
    let id = f.make("Mail");
    f.state(
        &id,
        SessionState {
            blocking_refused: Some(0),
            ..SessionState::default()
        },
    );
    assert_eq!(f.apps()[0]["blocking"], false);
    assert_eq!(f.apps()[0]["rejectCookies"], true);
}

#[test]
fn an_app_from_before_the_switch_keeps_its_cookie_banners() {
    let f = fixture();
    let id = f.make("Mail");
    let mut record: Value = serde_json::from_slice(&fs::read(f.record(&id)).unwrap()).unwrap();
    record.as_object_mut().unwrap().remove("reject_cookies");
    fs::write(f.record(&id), record.to_string()).unwrap();
    assert_eq!(f.apps()[0]["rejectCookies"], false);
}

#[test]
fn a_save_that_leaves_blocking_alone_keeps_what_the_record_says() {
    let f = fixture();
    let id = f.make("Mail");
    f.state(
        &id,
        SessionState {
            blocking_refused: Some(0),
            ..SessionState::default()
        },
    );
    let change = with(draft("t", "Mail"), "icon", json!("keep"));
    let change = with(change, "blocking", Value::Null);

    f.ok("change_app", json!({ "id": id, "draft": change }));

    let record: Value = serde_json::from_slice(&fs::read(f.record(&id)).unwrap()).unwrap();
    assert_eq!(record["blocking"], true);
    assert_eq!(record["blocking_asked"], 0);
    let new = with(draft("o", "Other"), "blocking", Value::Null);
    assert_eq!(f.ok("make_app", json!({ "draft": new }))["blocking"], true);
}

#[test]
fn what_an_app_noticed_and_what_is_known_of_its_site_are_listed() {
    let f = fixture();
    let id = f.make("Mail");
    let other = with(draft("o", "Other"), "url", "example.com".into());
    f.ok("make_app", json!({ "draft": other }));
    let listed = |at: usize| {
        let app = f.apps()[at].clone();
        json!([app["detected"], app["notificationsRefused"]])
    };
    let none = json!({ "notifications": false, "unreadCount": false });
    let both = json!({ "notifications": true, "unreadCount": true });
    assert_eq!(listed(0), json!([both, false]));
    assert_eq!(listed(1), json!([none, false]));

    let other = f.apps()[1]["id"].as_str().unwrap().to_owned();
    f.state(
        &other,
        SessionState {
            detected: Detected {
                notifications: true,
                unread_count: false,
            },
            mac_refuses: true,
            ..SessionState::default()
        },
    );
    let noticed = json!({ "notifications": true, "unreadCount": false });
    assert_eq!(listed(1), json!([noticed, true]));
    let moved = SessionState {
        detected: Detected {
            notifications: true,
            unread_count: true,
        },
        detected_for: Some("old.example.com".into()),
        ..SessionState::default()
    };
    f.state(&other, moved);
    assert_eq!(listed(1), json!([none, false]));
    assert_eq!(f.apps()[0]["id"], *id);
}

#[test]
fn only_the_notification_settings_of_an_existing_app_are_opened() {
    let f = fixture();
    let id = f.make("Mail");
    let args = json!({ "id": id });

    f.ok("open_notification_settings", args.clone());

    let address = format!(
        "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=com.thomasguillot.islnd.site.{id}"
    );
    assert_eq!(*f.mac.settings.lock().unwrap(), [address]);
    for id in ["aaaaaaaa", "x&id=com.apple.mail", "../apps"] {
        assert!(
            f.invoke("open_notification_settings", json!({ "id": id }))
                .is_err()
        );
    }
    assert_eq!(f.mac.settings.lock().unwrap().len(), 1);
    f.mac.cannot_open_settings.store(true, Ordering::SeqCst);
    assert_eq!(f.code("open_notification_settings", args), "unexpected");
}

#[test]
fn the_presets_of_the_page_support_what_is_known_of_their_sites() {
    let presets = include_str!("../../../packages/ui/src/presets.ts");
    let mut found = 0;
    for line in presets.lines().filter(|line| line.contains("{ slug: ")) {
        let url = line.split_once("url: \"").unwrap().1;
        let url = Url::parse(url.split_once('"').unwrap().0).unwrap();
        let known = known(&url);
        let expected: Vec<_> = [
            (known.notifications, "notifications: true"),
            (known.unread_count, "unreadCount: true"),
        ]
        .iter()
        .filter_map(|&(is_known, name)| is_known.then_some(name))
        .collect();
        let supports = line
            .split_once("supports: { ")
            .map(|(_, rest)| rest.split_once(" }").unwrap().0);
        let expected = (!expected.is_empty()).then(|| expected.join(", "));
        assert_eq!(supports, expected.as_deref(), "{url}");
        found += 1;
    }
    assert!(found > 20);
}

#[test]
fn a_dropped_picture_is_read_like_a_chosen_one() {
    let f = fixture();
    let read =
        |bytes: &[u8]| f.invoke("read_picture", json!({ "picture": STANDARD.encode(bytes) }));
    let script =
        b"<svg xmlns='http://www.w3.org/2000/svg'><script href='http://127.0.0.1/x'/></svg>";

    for drawn in [
        &png(64)[..],
        b"<svg></svg>",
        b"\0\0\x01\0\x01\0",
        b"icns",
        script,
    ] {
        let url = read(drawn).unwrap();
        assert!(url.as_str().unwrap().starts_with("data:image/png;base64,"));
        assert_eq!(data_url_bytes(&url), png(824));
        assert_eq!(*f.mac.drawn.lock().unwrap(), drawn);
    }

    f.mac.drawn.lock().unwrap().clear();
    let mut large = b"<svg>".to_vec();
    large.resize((1 << 20) + 1, b' ');
    assert_eq!(read(&large).unwrap_err()["code"], "picture_too_large");
    for mark in [&b"GIF89a"[..], b"icns"] {
        let mut vast = mark.to_vec();
        vast.resize((10 << 20) + 9, 0);
        assert_eq!(read(&vast).unwrap_err()["code"], "picture_too_large");
    }
    for broken in [&b""[..], b"GIF89a", b"plain text"] {
        assert_eq!(read(broken).unwrap_err()["code"], "picture_unsupported");
    }
    assert_eq!(
        f.code("read_picture", json!({ "picture": "not base64!" })),
        "picture_unsupported"
    );
    assert!(f.mac.drawn.lock().unwrap().is_empty());
    assert_eq!(read(b"<svg/>").unwrap_err()["code"], "picture_unsupported");
}

#[test]
fn a_chosen_ico_is_drawn_too() {
    let f = fixture();
    let path = f.dir.path().join("favicon.ico");
    fs::write(&path, b"\0\0\x01\0\x01\0").unwrap();
    *f.mac.picture.lock().unwrap() = Some(path);
    let url = f.ok("choose_picture", json!({}));
    assert_eq!(data_url_bytes(&url), png(824));
}

#[test]
fn the_block_lists_are_looked_at_after_an_app_is_made_or_changed() {
    let f = fixture();
    let woken = wakes(&f.app);
    let id = f.make("Mail");
    assert_eq!(woken.try_iter().count(), 1);
    let change = json!({ "id": id, "draft": draft("Mail", "Post") });
    f.ok("change_app", change);
    assert_eq!(woken.try_iter().count(), 1);
    assert_eq!(
        f.code(
            "change_app",
            json!({ "id": "abcdefgh", "draft": draft("x", "x") })
        ),
        "app_not_found"
    );
    assert_eq!(woken.try_iter().count(), 0);
}

#[test]
fn the_settings_an_app_asks_for_are_told_once() {
    let f = fixture();
    let id = f.make("Mail");
    assert_eq!(f.ok("take_wanted_settings", json!({})), Value::Null);
    let app = islnd_core::AppId::parse(&id).unwrap();
    islnd_core::ask_for_settings(&app, &f.paths()).unwrap();
    assert_eq!(f.ok("take_wanted_settings", json!({})), json!(id));
    assert_eq!(f.ok("take_wanted_settings", json!({})), Value::Null);
}
