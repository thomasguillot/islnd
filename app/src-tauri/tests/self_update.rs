use std::{
    collections::HashMap,
    fs::{self, Permissions},
    io::{BufRead, BufReader, Cursor, Write},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, atomic::AtomicBool, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use islnd_app::{
    Answer, ErrorCode, Failure, Maker, Setup, Source, System, Updates, builder, context,
};
use islnd_core::{Error, Paths, Running, SiteData, Trash, macos_version};
use islnd_site::SiteInfo;
use minisign::{KeyPair, SecretKey, sign};
use serde_json::{Value, json};
use tauri::{
    App, Listener,
    async_runtime::block_on,
    test::{MockRuntime, mock_builder},
};
use tempfile::TempDir;
use url::Url;

const NEW: &str = "99.0.0";
const HOUR: u64 = 60 * 60;
const SOON: Duration = Duration::from_secs(5);

struct Nobody;

impl Running for Nobody {
    fn is_running(&self, _: &str, _: &Path) -> bool {
        false
    }
}

impl Trash for Nobody {
    fn trash(&self, _: &Path) -> Result<(), Error> {
        unreachable!()
    }
}

impl System for Nobody {
    fn open(&self, _: &Path) -> bool {
        false
    }
    fn is_open(&self, _: &str) -> bool {
        false
    }
    fn ask_to_quit(&self, _: &str) {}
    fn open_settings(&self, _: &str) -> bool {
        false
    }
    fn look_up(&self, _: &Url, _: &AtomicBool) -> SiteInfo {
        unreachable!()
    }
    fn choose_picture(&self) -> Option<PathBuf> {
        None
    }
    fn draw_picture(&self, _: &[u8]) -> Result<Vec<u8>, Failure> {
        unreachable!()
    }
}

#[derive(Clone)]
enum Reply {
    Whole(Vec<u8>),
    /// Says it is longer than what comes before the connection ends.
    CutShort(Vec<u8>),
    /// Sends a part and then nothing more.
    Hangs(Vec<u8>),
}

#[derive(Default)]
struct Served {
    replies: HashMap<String, Reply>,
    asked: Vec<String>,
}

struct Server {
    base: Url,
    served: Arc<Mutex<Served>>,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let served: Arc<Mutex<Served>> = Arc::default();
        let shared = served.clone();
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let shared = shared.clone();
                thread::spawn(move || {
                    let lines = BufReader::new(&stream).lines().map_while(Result::ok);
                    let head: Vec<String> = lines.take_while(|line| !line.is_empty()).collect();
                    let path = head[0].split(' ').nth(1).unwrap().to_owned();
                    let reply = {
                        let mut served = shared.lock().unwrap();
                        served.asked.push(head.join("\n"));
                        served.replies.get(&path).cloned()
                    };
                    let (length, body, hangs) = match reply {
                        Some(Reply::Whole(body)) => (body.len(), body, false),
                        Some(Reply::CutShort(body)) => (body.len() * 2, body, false),
                        Some(Reply::Hangs(body)) => (body.len() * 2, body, true),
                        None => {
                            let no = "HTTP/1.1 404 No\r\nContent-Length: 0\r\n\r\n";
                            let _ = stream.write_all(no.as_bytes());
                            return;
                        }
                    };
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&body);
                    if hangs {
                        thread::sleep(SOON * 2);
                    }
                });
            }
        });
        Self {
            base: base.parse().unwrap(),
            served,
        }
    }

    fn serve(&self, path: &str, reply: Reply) {
        let mut served = self.served.lock().unwrap();
        served.replies.insert(path.to_owned(), reply);
    }

    fn asked(&self) -> Vec<String> {
        self.served.lock().unwrap().asked.clone()
    }
}

/// The keys as `tauri signer generate` writes them.
struct Keys {
    public: String,
    secret: SecretKey,
}

fn keys() -> Keys {
    let KeyPair { pk, sk } = KeyPair::generate_unencrypted_keypair().unwrap();
    Keys {
        public: STANDARD.encode(pk.to_box().unwrap().to_string()),
        secret: sk,
    }
}

fn signed(archive: &[u8], keys: &Keys, version: Option<&str>) -> String {
    let version = version.map_or_else(String::new, |version| format!("\tversion:{version}"));
    let trusted = format!("timestamp:1\tfile:islnd.app.tar.gz{version}");
    let signature = sign(
        None,
        &keys.secret,
        Cursor::new(archive),
        Some(&trusted),
        None,
    );
    STANDARD.encode(signature.unwrap().to_string())
}

fn write_app(folder: &Path, version: &str) -> PathBuf {
    let bundle = folder.join("islnd.app");
    fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
    fs::write(bundle.join("Contents/Info.plist"), version).unwrap();
    let program = bundle.join("Contents/MacOS/islnd");
    fs::write(&program, version).unwrap();
    fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
    program
}

fn archive_of(version: &str) -> Vec<u8> {
    let folder = tempfile::tempdir().unwrap();
    write_app(folder.path(), version);
    let archive = folder.path().join("islnd.app.tar.gz");
    let done = Command::new("/usr/bin/tar")
        .env("COPYFILE_DISABLE", "1")
        .args(["-czf".as_ref(), archive.as_os_str(), "-C".as_ref()])
        .args([folder.path().as_os_str(), "islnd.app".as_ref()])
        .status()
        .unwrap();
    assert!(done.success());
    fs::read(archive).unwrap()
}

struct Mac {
    app: App<MockRuntime>,
    server: Server,
    keys: Keys,
    updates: Updates,
    maker: Maker,
    program: PathBuf,
    folder: TempDir,
}

fn mac() -> Mac {
    let (server, keys) = (Server::new(), keys());
    let folder = tempfile::tempdir().unwrap();
    let program = write_app(&folder.path().join("apps"), "old");
    let data = folder.path().join("data");
    let updates = Updates::new(
        &data,
        Some(Source::at(&server.base, &keys.public)),
        program.clone(),
    );
    let setup = Setup {
        paths: Paths {
            data,
            apps: folder.path().join("made"),
        },
        data: SiteData {
            library: folder.path().join("Library"),
            temporary: folder.path().join("C"),
        },
        template: folder.path().join("template"),
        macos: 26,
        quit_wait: Duration::ZERO,
    };
    Mac {
        app: builder(mock_builder()).build(context()).unwrap(),
        maker: Maker::new(setup, Box::new(Nobody)),
        server,
        keys,
        updates,
        program,
        folder,
    }
}

impl Mac {
    fn latest(&self, version: &str, signature: &str, more: &Value) {
        let mut latest = json!({
            "version": version,
            "notes": "- From latest.json",
            "minimumSystemVersion": "26.0",
            "platforms": { "darwin-aarch64": {
                "url": self.server.base.join("files/islnd.app.tar.gz").unwrap(),
                "signature": signature,
            } },
        });
        let latest_fields = latest.as_object_mut().unwrap();
        latest_fields.extend(more.as_object().unwrap().clone());
        self.serve("/latest.json", &latest);
    }

    fn serve(&self, path: &str, value: &Value) {
        let body = Reply::Whole(value.to_string().into_bytes());
        self.server.serve(path, body);
    }

    /// Everything as release.sh would put it on GitHub.
    fn publish(&self, version: &str) -> Vec<u8> {
        let archive = archive_of(version);
        let signature = signed(&archive, &self.keys, Some(version));
        self.latest(version, &signature, &json!({}));
        self.offer(Reply::Whole(archive.clone()));
        archive
    }

    fn offer(&self, reply: Reply) {
        self.server.serve("/files/islnd.app.tar.gz", reply);
    }

    fn turn_back(&self, what: &str, seconds: u64) {
        let file = self.folder.path().join("data/updates.json");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let mut kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        kept[what] = json!(now.as_secs() - seconds);
        fs::write(&file, kept.to_string()).unwrap();
    }

    fn look(&self, asked: bool) -> Result<Answer, Failure> {
        block_on(self.updates.look(self.app.handle(), asked))
    }

    fn found(&self, asked: bool) -> Option<String> {
        self.look(asked).unwrap().update.map(|new| new.version)
    }

    fn download(&self) -> Result<(), Failure> {
        block_on(self.updates.download(self.app.handle()))
    }

    fn install(&self) -> Result<(), Failure> {
        self.updates.install(&self.maker, Duration::from_millis(50))
    }

    fn installed(&self) -> String {
        let apps = self.folder.path().join("apps");
        let left: Vec<_> = fs::read_dir(&apps).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "{left:?}");
        fs::read_to_string(&self.program).unwrap()
    }

    /// The download is refused, can't be installed, and leaves the app as it was.
    fn refuses(&self, code: ErrorCode) {
        assert_eq!(self.found(true).as_deref(), Some(NEW));
        assert_eq!(self.download().unwrap_err().code, code);
        assert_eq!(self.install().unwrap_err().code, ErrorCode::InvalidRequest);
        assert_eq!(self.installed(), "old");
    }
}

#[test]
fn a_good_update_takes_the_place_of_the_old_app() {
    let mac = mac();
    mac.publish(NEW);
    let (tell, told) = mpsc::channel();
    mac.app.listen_any("update-progress", move |event| {
        let _ = tell.send(serde_json::from_str::<Value>(event.payload()).unwrap());
    });
    assert_eq!(mac.found(true).as_deref(), Some(NEW));
    mac.download().unwrap();
    assert_eq!(mac.installed(), "old");
    let last = told.try_iter().last().unwrap();
    assert_eq!(last["received"], last["total"]);

    mac.install().unwrap();
    assert_eq!(mac.installed(), NEW);
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&mac.program), 0o755);
    assert_eq!(mode(&mac.folder.path().join("apps/islnd.app")), 0o755);
    assert!(mac.maker.pause_changes(Duration::ZERO).is_none());
}

#[test]
fn github_only_hears_that_islnd_asks() {
    let mac = mac();
    mac.publish(NEW);
    mac.found(true);
    mac.download().unwrap();
    let asked = mac.server.asked();
    let paths: Vec<_> = asked
        .iter()
        .map(|head| head.split(' ').nth(1).unwrap())
        .collect();
    assert_eq!(
        paths,
        ["/latest.json", "/releases", "/files/islnd.app.tar.gz"]
    );
    for head in asked {
        let head = head.to_lowercase();
        let mut names: Vec<_> = head
            .lines()
            .skip(1)
            .map(|line| line.split_once(':').unwrap().0)
            .collect();
        names.retain(|name| *name != "accept-encoding");
        names.sort_unstable();
        assert_eq!(names, ["accept", "host", "user-agent"]);
        assert!(head.contains("user-agent: islnd\n") || head.ends_with("user-agent: islnd"));
    }
}

#[test]
fn a_download_that_was_changed_is_refused() {
    let mac = mac();
    let mut archive = mac.publish(NEW);
    let middle = archive.len() / 2;
    archive[middle] ^= 1;
    mac.offer(Reply::Whole(archive));
    mac.refuses(ErrorCode::UpdateNotTrusted);
}

#[test]
fn a_download_signed_with_another_key_is_refused() {
    let mac = mac();
    let archive = mac.publish(NEW);
    mac.latest(NEW, &signed(&archive, &keys(), Some(NEW)), &json!({}));
    mac.refuses(ErrorCode::UpdateNotTrusted);
    mac.latest(NEW, "not a signature", &json!({}));
    mac.refuses(ErrorCode::UpdateNotTrusted);
}

#[test]
fn an_old_version_that_is_announced_as_new_is_refused() {
    let mac = mac();
    let archive = archive_of("0.0.1");
    mac.offer(Reply::Whole(archive.clone()));
    for version in [Some("0.0.1"), None] {
        mac.latest(NEW, &signed(&archive, &mac.keys, version), &json!({}));
        mac.refuses(ErrorCode::UpdateNotTrusted);
    }
}

#[test]
fn a_download_that_ends_early_is_refused() {
    let mac = mac();
    let archive = mac.publish(NEW);
    mac.offer(Reply::CutShort(archive));
    mac.refuses(ErrorCode::UpdateDownloadFailed);
    mac.offer(Reply::Whole(Vec::new()));
    mac.refuses(ErrorCode::UpdateNotTrusted);
}

#[test]
fn a_download_that_is_gone_can_be_tried_again() {
    let mac = mac();
    let archive = mac.publish(NEW);
    mac.server
        .served
        .lock()
        .unwrap()
        .replies
        .remove("/files/islnd.app.tar.gz");
    mac.refuses(ErrorCode::UpdateDownloadFailed);
    mac.offer(Reply::Whole(archive));
    mac.download().unwrap();
    mac.install().unwrap();
    assert_eq!(mac.installed(), NEW);
}

#[test]
fn a_download_can_be_stopped() {
    let mac = mac();
    let archive = mac.publish(NEW);
    mac.offer(Reply::Hangs(archive));
    mac.found(true);
    let (tell, told) = mpsc::channel();
    mac.app
        .listen_any("update-progress", move |_| tell.send(()).unwrap());
    thread::scope(|scope| {
        let updates = &mac.updates;
        scope.spawn(move || {
            told.recv_timeout(SOON).unwrap();
            updates.cancel();
        });
        let failure = block_on(mac.updates.download(mac.app.handle())).unwrap_err();
        assert_eq!(failure.code, ErrorCode::UpdateCancelled);
    });
    assert_eq!(mac.install().unwrap_err().code, ErrorCode::InvalidRequest);
    assert_eq!(mac.installed(), "old");
}

#[test]
fn an_older_or_the_same_version_isnt_an_update() {
    let mac = mac();
    let current = mac.look(true).unwrap_err();
    assert_eq!(current.code, ErrorCode::UpdateCheckFailed);
    let installed = mac.app.package_info().version.to_string();
    for version in ["0.0.1", &installed] {
        mac.publish(version);
        let answer = mac.look(true).unwrap();
        assert_eq!(answer.current, installed);
        assert!(answer.update.is_none());
        let refused = mac.download().unwrap_err();
        assert_eq!(refused.code, ErrorCode::InvalidRequest);
    }
}

#[test]
fn islnd_looks_by_itself_once_a_day_and_quietly() {
    let mac = mac();
    mac.publish("0.0.1");
    let answer = mac.look(false).unwrap();
    assert!(answer.update.is_none());
    assert_eq!(answer.retry_in, None);
    mac.publish(NEW);
    assert_eq!(mac.found(false), None);
    mac.turn_back("looked", 23 * HOUR);
    assert_eq!(mac.found(false), None);
    assert_eq!(mac.server.asked().len(), 1);
    assert_eq!(mac.found(true).as_deref(), Some(NEW));
    mac.turn_back("looked", 24 * HOUR);
    assert_eq!(mac.found(false).as_deref(), Some(NEW));
}

#[test]
fn a_check_without_an_answer_is_tried_again_after_an_hour() {
    let mac = mac();
    let retry_in = || mac.look(false).unwrap().retry_in.unwrap();
    assert!((HOUR - 5..=HOUR).contains(&retry_in()));
    mac.publish(NEW);
    mac.turn_back("tried", HOUR / 2);
    assert!((HOUR / 2 - 5..=HOUR / 2).contains(&retry_in()));
    assert_eq!(mac.server.asked().len(), 1);
    mac.turn_back("tried", HOUR);
    let answer = mac.look(false).unwrap();
    assert_eq!(answer.update.unwrap().version, NEW);
    assert_eq!(answer.retry_in, None);
    mac.turn_back("looked", 23 * HOUR);
    assert_eq!(mac.found(false), None);
}

#[test]
fn the_page_is_told_when_macos_will_ask_for_a_password() {
    let mac = mac();
    mac.publish(NEW);
    let told = || serde_json::to_value(mac.look(true).unwrap()).unwrap();
    assert_eq!(told()["update"]["needsPassword"], false);
    let apps = mac.folder.path().join("apps");
    fs::set_permissions(&apps, Permissions::from_mode(0o555)).unwrap();
    let answer = told();
    fs::set_permissions(&apps, Permissions::from_mode(0o755)).unwrap();
    assert_eq!(answer["update"]["needsPassword"], true);
}

#[test]
fn islnd_doesnt_look_by_itself_when_that_is_off() {
    let mac = mac();
    mac.publish(NEW);
    assert!(mac.updates.is_automatic());
    assert!(!mac.updates.set_automatic(false));
    assert_eq!(mac.found(false), None);
    assert!(mac.server.asked().is_empty());
    assert_eq!(mac.found(true).as_deref(), Some(NEW));
    assert!(mac.updates.set_automatic(true));
    assert_eq!(mac.found(false).as_deref(), Some(NEW));
}

#[test]
fn a_skipped_version_is_only_spoken_of_when_asked() {
    let mac = mac();
    mac.publish(NEW);
    mac.updates.skip(NEW).unwrap();
    assert_eq!(mac.found(false), None);
    assert_eq!(mac.found(true).as_deref(), Some(NEW));
}

#[test]
fn the_notes_come_from_github_or_else_from_latest_json() {
    let mac = mac();
    mac.publish(NEW);
    let texts = || -> Vec<String> {
        let notes = mac.look(true).unwrap().update.unwrap().notes;
        let notes = serde_json::to_value(notes).unwrap();
        let notes = notes.as_array().unwrap();
        notes
            .iter()
            .map(|note| {
                let text = &note["blocks"][0]["parts"][0]["text"];
                format!("{} {}", note["version"], text).replace('"', "")
            })
            .collect()
    };
    let own = ["99.0.0 From latest.json"];
    assert_eq!(texts(), own);
    mac.serve("/releases", &json!({ "message": "rate limited" }));
    assert_eq!(texts(), own);
    let release = |tag: &str, body: &str| json!({ "tag_name": tag, "body": body, "draft": false, "prerelease": false });
    mac.serve(
        "/releases",
        &json!([
            release("v98.0.0", "- Before"),
            release("v99.0.0", "- Newest")
        ]),
    );
    assert_eq!(texts(), ["99.0.0 Newest", "98.0.0 Before"]);
}

#[test]
fn a_version_this_mac_cant_run_or_that_is_elsewhere_isnt_offered() {
    let mac = mac();
    mac.publish(NEW);
    mac.latest(NEW, "", &json!({ "minimumSystemVersion": "999.0" }));
    let failure = mac.look(true).unwrap_err();
    assert_eq!(failure.code, ErrorCode::UpdateNeedsMacos);
    let [major, minor, patch] = macos_version();
    let patched = format!("{major}.{minor}.{}", patch + 1);
    mac.latest(NEW, "", &json!({ "minimumSystemVersion": patched }));
    let failure = mac.look(true).unwrap_err();
    assert_eq!(failure.code, ErrorCode::UpdateNeedsMacos);
    let this = format!("{major}.{minor}.{patch}");
    mac.latest(NEW, "", &json!({ "minimumSystemVersion": this }));
    assert_eq!(mac.found(true).as_deref(), Some(NEW));
    for unreadable in [json!("soon"), json!(null)] {
        mac.latest(NEW, "", &json!({ "minimumSystemVersion": unreadable }));
        let failure = mac.look(true).unwrap_err();
        assert_eq!(failure.code, ErrorCode::UpdateCheckFailed);
    }
    let elsewhere =
        json!({ "darwin-aarch64": { "url": "https://example.com/a.tar.gz", "signature": "" } });
    mac.latest(NEW, "", &json!({ "platforms": elsewhere }));
    let failure = mac.look(true).unwrap_err();
    assert_eq!(failure.code, ErrorCode::UpdateCheckFailed);
}

#[test]
fn an_islnd_without_a_key_asks_nobody_and_says_so() {
    let mac = mac();
    let config = context::<MockRuntime>().config().plugins.0["updater"].clone();
    let key = config["pubkey"].as_str().unwrap();
    if !key.starts_with("PLACEHOLDER") {
        return;
    }
    let source = Source::at(&mac.server.base, key);
    let updates = Updates::new(mac.folder.path(), Some(source), mac.program.clone());
    let look = |asked| block_on(updates.look(mac.app.handle(), asked));
    assert_eq!(look(true).unwrap_err().code, ErrorCode::UpdateNoKey);
    assert!(look(false).unwrap().update.is_none());
    assert!(mac.server.asked().is_empty());
}

#[test]
fn nothing_is_replaced_while_an_app_is_being_changed() {
    let mac = mac();
    mac.publish(NEW);
    mac.found(true);
    mac.download().unwrap();
    let change = mac.maker.pause_changes(Duration::ZERO).unwrap();
    assert_eq!(mac.install().unwrap_err().code, ErrorCode::UpdateBusy);
    assert_eq!(mac.installed(), "old");
    drop(change);
    mac.install().unwrap();
    assert_eq!(mac.installed(), NEW);
}

#[test]
fn an_app_that_was_moved_meanwhile_is_left_alone() {
    let mac = mac();
    mac.publish(NEW);
    mac.found(true);
    mac.download().unwrap();
    let apps = mac.folder.path().join("apps");
    fs::rename(apps.join("islnd.app"), apps.join("Other.app")).unwrap();
    assert_eq!(mac.install().unwrap_err().code, ErrorCode::UpdateNoPlace);
    let kept = fs::read_to_string(apps.join("Other.app/Contents/MacOS/islnd"));
    assert_eq!(kept.unwrap(), "old");
    assert!(mac.maker.pause_changes(Duration::ZERO).is_some());
}

#[test]
fn a_signed_archive_that_cant_be_unpacked_leaves_the_app_as_it_was() {
    let mac = mac();
    let rubbish = b"not an archive".to_vec();
    mac.latest(NEW, &signed(&rubbish, &mac.keys, Some(NEW)), &json!({}));
    mac.offer(Reply::Whole(rubbish));
    mac.found(true);
    mac.download().unwrap();
    assert_eq!(
        mac.install().unwrap_err().code,
        ErrorCode::UpdateNotInstalled
    );
    assert_eq!(mac.installed(), "old");
    assert!(mac.maker.pause_changes(Duration::ZERO).is_some());
}
