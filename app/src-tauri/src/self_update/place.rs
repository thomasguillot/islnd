use std::{
    ffi::CString,
    io,
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use crate::error::{ErrorCode, Failure};

/// Where the running islnd is, once that is known to be somewhere it can be replaced.
#[derive(Debug, PartialEq)]
pub struct Place {
    pub program: PathBuf,
    pub bundle: PathBuf,
    /// macOS asks for an administrator's password before anything there can change.
    pub needs_password: bool,
}

pub fn find(program: &Path) -> Result<Place, Failure> {
    let refused = |why: &str| Failure::new(ErrorCode::UpdateNoPlace, why);
    let moved = |_| refused("islnd isn't where it was opened any more");
    let program = program.canonicalize().map_err(moved)?;
    let bundle = bundle_of(&program).ok_or_else(|| refused("it doesn't run from islnd.app"))?;
    // macOS runs a downloaded app from such a copy until it is moved in the Finder.
    if bundle
        .components()
        .any(|part| part.as_os_str() == "AppTranslocation")
    {
        return Err(refused("macOS runs it from a temporary copy"));
    }
    if is_read_only(bundle)? {
        return Err(refused("it is on a disk that can't be written to"));
    }
    let folder = bundle.parent().unwrap_or(bundle);
    Ok(Place {
        needs_password: !is_writable(folder) || !is_writable(bundle),
        bundle: bundle.to_owned(),
        program,
    })
}

fn bundle_of(program: &Path) -> Option<&Path> {
    let folder = program.parent()?;
    let bundle = folder.parent()?.parent()?;
    let is_bundle = folder.ends_with("Contents/MacOS")
        && bundle.extension().is_some_and(|kind| kind == "app")
        && bundle.join("Contents/Info.plist").is_file();
    is_bundle.then_some(bundle)
}

fn is_read_only(path: &Path) -> io::Result<bool> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut volume = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: the path ends with a zero, and there is room for the answer.
    if unsafe { libc::statfs(path.as_ptr(), volume.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so it filled the answer in.
    let volume = unsafe { volume.assume_init() };
    Ok(volume.f_flags & libc::MNT_RDONLY as u32 != 0)
}

fn is_writable(path: &Path) -> bool {
    CString::new(path.as_os_str().as_bytes())
        // SAFETY: the pointer comes from a CString that lives until the call returns.
        .is_ok_and(|path| unsafe { libc::access(path.as_ptr(), libc::W_OK) } == 0)
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{self, Permissions},
        os::unix::fs::{PermissionsExt, symlink},
        process::Command,
    };

    use super::*;

    fn app(folder: &Path) -> PathBuf {
        let bundle = folder.join("islnd.app");
        fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        fs::write(bundle.join("Contents/Info.plist"), "").unwrap();
        let program = bundle.join("Contents/MacOS/islnd");
        fs::write(&program, "").unwrap();
        program
    }

    fn why(program: &Path) -> String {
        let failure = find(program).unwrap_err();
        assert_eq!(failure.code, ErrorCode::UpdateNoPlace);
        failure.detail.unwrap()
    }

    #[test]
    fn an_app_in_any_folder_of_its_own_can_be_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let program = app(&root);
        let place = find(&program).unwrap();
        assert_eq!(place.bundle, root.join("islnd.app"));
        assert!(!place.needs_password);

        symlink(root.join("islnd.app"), root.join("link.app")).unwrap();
        let through_link = root.join("link.app/Contents/MacOS/islnd");
        assert_eq!(find(&through_link).unwrap(), place);
    }

    #[test]
    fn a_folder_that_may_not_be_changed_needs_a_password() {
        let folder = tempfile::tempdir().unwrap();
        let program = app(folder.path());
        fs::set_permissions(folder.path(), Permissions::from_mode(0o555)).unwrap();
        let place = find(&program);
        fs::set_permissions(folder.path(), Permissions::from_mode(0o755)).unwrap();
        assert!(place.unwrap().needs_password);
    }

    #[test]
    fn a_program_outside_an_app_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("islnd");
        fs::write(&program, "").unwrap();
        assert_eq!(why(&program), "it doesn't run from islnd.app");
        assert_eq!(
            why(&folder.path().join("gone")),
            "islnd isn't where it was opened any more"
        );
    }

    #[test]
    fn the_temporary_copy_macos_makes_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let program = app(&folder.path().join("AppTranslocation/1/d"));
        assert_eq!(why(&program), "macOS runs it from a temporary copy");
    }

    #[test]
    fn a_disk_image_is_never_written_to() {
        let folder = tempfile::tempdir().unwrap();
        let (files, image, at) = (
            folder.path().join("files"),
            folder.path().join("islnd.dmg"),
            folder.path().join("at"),
        );
        app(&files);
        let hdiutil = |args: &[&str], paths: &[&Path]| {
            let done = Command::new("/usr/bin/hdiutil")
                .args(args)
                .args(paths)
                .output()
                .unwrap();
            assert!(done.status.success(), "{done:?}");
        };
        hdiutil(
            &["create", "-quiet", "-format", "UDZO", "-srcfolder"],
            &[&files, &image],
        );
        hdiutil(
            &["attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint"],
            &[&at, &image],
        );
        let found = find(&at.join("islnd.app/Contents/MacOS/islnd"));
        hdiutil(&["detach", "-quiet", "-force"], &[&at]);
        let detail = found.unwrap_err().detail.unwrap();
        assert_eq!(detail, "it is on a disk that can't be written to");
    }
}
