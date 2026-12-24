use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use memchr::memmem;
use rayon::prelude::*;
use zb_core::Error;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "macos")]
pub(crate) mod macho;
mod phar;
mod php_serialize;
pub(crate) mod text;

#[cfg(target_os = "linux")]
pub use linux::patch_placeholders;

#[cfg(target_os = "macos")]
pub use macos::relocate_keg;

/// The start of the folder, in Homebrew's prefix, that a padded bottle is
/// built in. Such a bottle holds paths that the relocation does not know.
const PADDED_BUILD_FOLDER: &[u8] = b"/.brew-padded-";

/// Read a file, also one that its owner has no right to read. Its mode is the
/// same after that.
pub(crate) fn read_any_mode(path: &Path) -> io::Result<Vec<u8>> {
    match fs::read(path) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => {
            let old = fs::metadata(path)?.permissions();
            fs::set_permissions(path, fs::Permissions::from_mode(old.mode() | 0o400))?;
            let content = fs::read(path);
            fs::set_permissions(path, old)?;
            content
        }
        content => content,
    }
}

/// Whether a file or a link in `folder` names the folder of a padded build. A
/// file that `read` has no right to read may do so, and counts as one.
pub(crate) fn is_padded(
    folder: &Path,
    read: fn(&Path) -> io::Result<Vec<u8>>,
) -> Result<bool, Error> {
    let entries = walkdir::WalkDir::new(folder)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(Error::store("failed to read an unpacked package"))?;
    entries
        .par_iter()
        .map(|entry| {
            let content = if entry.path_is_symlink() {
                fs::read_link(entry.path()).map(|to| to.into_os_string().into_encoded_bytes())
            } else if entry.file_type().is_file() {
                read(entry.path())
            } else {
                return Ok(false);
            };
            match content {
                Ok(content) => Ok(memmem::find(&content, PADDED_BUILD_FOLDER).is_some()),
                Err(e) if e.kind() == ErrorKind::PermissionDenied => Ok(true),
                Err(e) => Err(Error::store("failed to read an unpacked file")(e)),
            }
        })
        .try_reduce(|| false, |a, b| Ok(a || b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_stays_unreadable_counts_as_padded() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("secret");
        fs::write(&file, "text").unwrap();
        let denied = |_: &Path| Err(ErrorKind::PermissionDenied.into());
        assert!(is_padded(folder.path(), denied).unwrap());
        assert!(!is_padded(folder.path(), read_any_mode).unwrap());
    }

    /// Only reads. Run it with `cargo test -p zb_io real_packages -- --ignored`.
    #[test]
    #[ignore = "needs real packages in /opt/rubrew"]
    fn no_real_packages_look_padded() {
        let mut packages = 0;
        for package in fs::read_dir("/opt/rubrew/Cellar").unwrap() {
            let package = package.unwrap().path();
            assert!(
                !is_padded(&package, |path| fs::read(path)).unwrap(),
                "{}",
                package.display()
            );
            packages += 1;
        }
        assert!(packages > 0);
        println!("{packages} packages");
    }
}
