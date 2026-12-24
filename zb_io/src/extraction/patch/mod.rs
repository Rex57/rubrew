use std::fs;
use std::io::ErrorKind;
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

/// Whether a file or a link in `folder` names the folder of a padded build.
pub(crate) fn is_padded(folder: &Path) -> Result<bool, Error> {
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
                fs::read(entry.path())
            } else {
                return Ok(false);
            };
            match content {
                Ok(content) => Ok(memmem::find(&content, PADDED_BUILD_FOLDER).is_some()),
                // The relocation also leaves such a file as it is.
                Err(e) if e.kind() == ErrorKind::PermissionDenied => Ok(false),
                Err(e) => Err(Error::store("failed to read an unpacked file")(e)),
            }
        })
        .try_reduce(|| false, |a, b| Ok(a || b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only reads. Run it with `cargo test -p zb_io real_packages -- --ignored`.
    #[test]
    #[ignore = "needs real packages in /opt/rubrew"]
    fn no_real_packages_look_padded() {
        let mut packages = 0;
        for package in fs::read_dir("/opt/rubrew/Cellar").unwrap() {
            let package = package.unwrap().path();
            assert!(!is_padded(&package).unwrap(), "{}", package.display());
            packages += 1;
        }
        assert!(packages > 0);
        println!("{packages} packages");
    }
}
