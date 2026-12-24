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

/// Whether a file or a link in `folder` names the folder of a padded build.
/// `read_denied` gets each file that there is no right to read, one at a time:
/// two names of one file have the same mode. A file that it cannot read may
/// name the folder, and counts as one that does.
pub(crate) fn is_padded(
    folder: &Path,
    read_denied: fn(&Path) -> io::Result<Vec<u8>>,
) -> Result<bool, Error> {
    let names_it = |content: &[u8]| memmem::find(content, PADDED_BUILD_FOLDER).is_some();
    let entries = walkdir::WalkDir::new(folder)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(Error::store("failed to read an unpacked package"))?;
    let checked = entries
        .par_iter()
        .map(|entry| {
            let content = if entry.path_is_symlink() {
                fs::read_link(entry.path()).map(|to| to.into_os_string().into_encoded_bytes())
            } else if entry.file_type().is_file() {
                fs::read(entry.path())
            } else {
                return Ok(Some(false));
            };
            match content {
                Ok(content) => Ok(Some(names_it(&content))),
                Err(e) if e.kind() == ErrorKind::PermissionDenied => Ok(None),
                Err(e) => Err(Error::store("failed to read an unpacked file")(e)),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if checked.contains(&Some(true)) {
        return Ok(true);
    }
    for (entry, _) in entries.iter().zip(checked).filter(|(_, c)| c.is_none()) {
        match read_denied(entry.path()) {
            Ok(content) if !names_it(&content) => {}
            Err(e) if e.kind() != ErrorKind::PermissionDenied => {
                return Err(Error::store("failed to read an unpacked file")(e));
            }
            _ => return Ok(true),
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_stays_unreadable_counts_as_padded() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("secret");
        fs::write(&file, "text").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(is_padded(folder.path(), |path| fs::read(path)).unwrap());
        assert!(!is_padded(folder.path(), read_any_mode).unwrap());
    }

    #[test]
    fn one_unreadable_file_with_many_names() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("secret");
        fs::write(&file, "text").unwrap();
        for n in 0..20 {
            fs::hard_link(&file, folder.path().join(n.to_string())).unwrap();
        }
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        for _ in 0..200 {
            assert!(!is_padded(folder.path(), read_any_mode).unwrap());
            assert_eq!(
                fs::metadata(&file).unwrap().permissions().mode() & 0o7777,
                0
            );
        }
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
