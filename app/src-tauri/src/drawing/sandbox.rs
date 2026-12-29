use std::{
    ffi::{CStr, c_char, c_int},
    mem::transmute,
    ptr,
};

// WebKit's processes have sandboxes of their own. This one is for code that broke out of them
// into the process they talk to, so it leaves only what drawing needs. The window server is one
// of the services it does without, as it would name every open window. The network isn't fully
// closed: a background download can still go out through nsurlsessiond, which WebKit needs.
const PROFILE: &CStr = cr#"(version 1)
(allow default)
(deny network* system-socket)
(deny process-fork process-exec* lsopen appleevent-send)
(deny process-info* signal)
(allow process-info-rusage)
(deny device-camera device-microphone)
(deny user-preference-read user-preference-write)
(deny file-write* file-read-data)
(allow file-read-data
    (subpath "/System") (subpath "/usr/lib") (subpath "/usr/share") (subpath "/Library/Fonts"))
(deny mach-lookup
    (global-name-prefix "com.apple.pasteboard.")
    (global-name-prefix "com.apple.windowserver")
    (global-name-prefix "com.apple.coreservices.")
    (global-name-prefix "com.apple.CoreServices.")
    (global-name-prefix "com.apple.lsd.")
    (global-name-prefix "com.apple.dock.")
    (global-name-prefix "com.apple.distributed_notifications")
    (global-name-prefix "com.apple.metadata.mds")
    (global-name-prefix "com.apple.tccd")
    (global-name-prefix "com.apple.SecurityServer")
    (global-name-prefix "com.apple.securityd")
    (global-name-prefix "com.apple.accountsd")
    (global-name-prefix "com.apple.cfprefsd")
    (global-name-prefix "com.apple.dnssd")
    (global-name-prefix "com.apple.usernotifications"))
"#;

/// Only had by a process that has given up everything else.
pub struct Locked(());

pub fn lock_down() -> Option<Locked> {
    type Init = unsafe extern "C" fn(*const c_char, u64, *mut *mut c_char) -> c_int;
    // Looked up rather than linked, as it is deprecated: without it, Islnd must still start.
    // SAFETY: the name is a C string.
    let init = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"sandbox_init".as_ptr()) };
    if init.is_null() {
        return None;
    }
    // SAFETY: this is how sandbox.h declares it, and it may leave the message out.
    let result = unsafe { transmute::<*mut _, Init>(init)(PROFILE.as_ptr(), 0, ptr::null_mut()) };
    (result == 0).then_some(Locked(()))
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        env,
        ffi::{CStr, CString, c_char, c_int},
        fs,
        net::{TcpListener, TcpStream},
        os::unix::{fs::PermissionsExt, process::parent_id},
        path::Path,
        process::{Command, id},
        ptr,
    };

    use objc2::{ClassType, msg_send, rc::Retained};
    use objc2_app_kit::{NSPasteboard, NSWorkspace};
    use objc2_foundation::{NSString, NSURL};

    use super::lock_down;

    const PATH: c_int = 1;
    const GLOBAL_NAME: c_int = 2;

    unsafe extern "C" {
        fn sandbox_check(process: c_int, operation: *const c_char, filter: c_int, ...) -> c_int;
    }

    fn allowed(result: c_int) -> bool {
        // Anything else means that the question was wrong.
        assert!(result == 0 || result == 1, "{result}");
        result == 0
    }

    fn may(operation: &str) -> bool {
        let operation = CString::new(operation).unwrap();
        // SAFETY: both are C strings, and without a filter there is nothing more to pass.
        allowed(unsafe { sandbox_check(id() as c_int, operation.as_ptr(), 0) })
    }

    fn may_with(operation: &CStr, filter: c_int, value: &str) -> bool {
        let value = CString::new(value).unwrap();
        // SAFETY: as above, and the filters used here take a C string.
        allowed(unsafe { sandbox_check(id() as c_int, operation.as_ptr(), filter, value.as_ptr()) })
    }

    // What this process can do, by trying it where that is harmless and by asking otherwise.
    fn abilities(folder: &Path, port: u16) -> Vec<(String, bool)> {
        let app = NSString::from_str(folder.join("Test.app").to_str().unwrap());
        // SAFETY: without a buffer it only counts.
        let processes = unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
        // SAFETY: signal 0 only asks whether one could be sent.
        let signal = unsafe { libc::kill(parent_id() as c_int, 0) };
        let workspace = NSWorkspace::sharedWorkspace();
        // SAFETY: as declared, except that it gives nothing when it is out of reach.
        let clipboard: Option<Retained<NSPasteboard>> =
            unsafe { msg_send![NSPasteboard::class(), generalPasteboard] };
        let mut found: Vec<(String, bool)> = [
            ("read home", fs::read_dir(env::home_dir().unwrap()).is_ok()),
            ("read disks", fs::read_dir("/Volumes").is_ok()),
            ("read files", fs::read(folder.join("file")).is_ok()),
            ("write", fs::write(folder.join("new"), "").is_ok()),
            ("connect", TcpStream::connect(("127.0.0.1", port)).is_ok()),
            ("run", Command::new("/usr/bin/true").status().is_ok()),
            (
                "open an app",
                workspace.openURL(&NSURL::fileURLWithPath(&app)),
            ),
            (
                "read the clipboard's types",
                clipboard.is_some_and(|clipboard| clipboard.types().is_some()),
            ),
            ("list processes", processes > 0),
            ("signal", signal == 0),
            (
                "process-exec",
                may_with(c"process-exec*", PATH, "/usr/bin/true"),
            ),
        ]
        .map(|(name, can)| (name.to_owned(), can))
        .into();
        for operation in [
            "appleevent-send",
            "device-camera",
            "device-microphone",
            "job-creation",
            "lsopen",
            "network-bind",
            "process-fork",
            "system-socket",
            "user-preference-read",
            "user-preference-write",
        ] {
            found.push((operation.into(), may(operation)));
        }
        for service in [
            "pasteboard.1",
            "windowserver.active",
            "coreservices.launchservicesd",
            "coreservices.appleevents",
            "CoreServices.coreservicesd",
            "lsd.mapdb",
            "dock.server",
            "distributed_notifications@Uv3",
            "metadata.mds",
            "tccd",
            "SecurityServer",
            "securityd.xpc",
            "accountsd.accountmanager",
            "cfprefsd.agent",
            "dnssd.service",
            "usernotifications.usernotificationservice",
        ] {
            found.push((
                service.into(),
                may_with(c"mach-lookup", GLOBAL_NAME, &format!("com.apple.{service}")),
            ));
        }
        found
    }

    // A sandbox can't be left again, so the test below runs this in a process of its own.
    #[test]
    #[ignore = "run by the next test"]
    fn in_a_child() {
        let Ok(folder) = env::var("ISLND_TRY_IN") else {
            return;
        };
        let port = env::var("ISLND_TRY_PORT").unwrap().parse().unwrap();
        if env::var_os("ISLND_TRY_LOCKED").is_some() {
            assert!(lock_down().is_some());
        }
        for (name, can) in abilities(folder.as_ref(), port) {
            println!("\ncan {name}: {can}");
        }
    }

    fn tried(locked: bool) -> BTreeMap<String, bool> {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("file"), "").unwrap();
        let program = folder.path().join("Test.app/Contents/MacOS/Test");
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::write(&program, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let info = "<plist><dict><key>CFBundleExecutable</key><string>Test</string>\
            <key>LSBackgroundOnly</key><true/></dict></plist>";
        fs::write(folder.path().join("Test.app/Contents/Info.plist"), info).unwrap();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut child = Command::new(env::current_exe().unwrap());
        child
            .args(["--exact", "drawing::sandbox::tests::in_a_child"])
            .args(["--ignored", "--nocapture"])
            .env("ISLND_TRY_IN", folder.path())
            .env(
                "ISLND_TRY_PORT",
                server.local_addr().unwrap().port().to_string(),
            );
        if locked {
            child.env("ISLND_TRY_LOCKED", "1");
        }
        let output = child.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .filter_map(|line| line.strip_prefix("can ")?.split_once(": "))
            .map(|(name, can)| (name.to_owned(), can == "true"))
            .collect()
    }

    #[test]
    fn a_locked_process_can_do_none_of_what_it_could_before() {
        let (before, after) = (tried(false), tried(true));
        assert_eq!(before.len(), 37);
        assert_eq!(
            before.keys().collect::<Vec<_>>(),
            after.keys().collect::<Vec<_>>()
        );
        for (when, tried, can) in [("before", before, true), ("after", after, false)] {
            let wrong: Vec<_> = tried.iter().filter(|(_, was)| **was != can).collect();
            assert!(wrong.is_empty(), "{when}: {wrong:?}");
        }
    }
}
