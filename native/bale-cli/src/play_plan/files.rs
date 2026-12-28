//! What play-plan writes: the address of an original, and copies of its bytes, for a look at it without the app. Nobody
//! else on the computer can read them.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use bale_core::film_media::MediaReader;
use bale_core::home_layout::new_id;

use super::options::Copied;
use crate::failure::{Done, Failure};

const PIECE: usize = 1 << 20;

/// A new file. One that is there already, or a link, is never opened.
fn new_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(0o600).open(path)
}

fn unwritten(path: &Path) -> impl Fn(io::Error) -> Failure {
    move |error| Failure::said(format!("{} can't be written: {error}", path.display()))
}

/// The address carries a grant. A file that is there already is replaced as a whole.
pub fn write_address(path: &Path, address: &str) -> Done {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty());
    let folder = folder.unwrap_or(Path::new("."));
    let temporary = folder.join(format!(".bale-play-url-{}", new_id()));
    let written = new_private(&temporary)
        .and_then(|mut file| file.write_all(address.as_bytes()))
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        // It may not be there.
        let _ = fs::remove_file(&temporary);
    }
    written.map_err(unwritten(path))
}

/// Returns how many bytes there were to copy. `reader`: the player's own.
pub fn copy(reader: &MediaReader, wanted: &Copied) -> Done<u64> {
    let original = || Failure::said("The film isn't one file.");
    let film = reader.file().ok_or_else(original)?;
    let mut file = new_private(&wanted.path).map_err(unwritten(&wanted.path))?;
    let mut piece = vec![0; PIECE];
    let end = film
        .length()
        .min(wanted.offset.saturating_add(wanted.bytes));
    let mut place = wanted.offset;
    while place < end {
        let size = usize::try_from(end - place).unwrap_or(PIECE).min(PIECE);
        let read = film.read(place, &mut piece[..size]);
        let read = read.map_err(|why| Failure::said(format!("The copy failed: {why:?}")))?;
        if read == 0 {
            break;
        }
        let written = file.write_all(&piece[..read]);
        written.map_err(unwritten(&wanted.path))?;
        place += read as u64;
    }
    Ok(place.saturating_sub(wanted.offset))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn an_address_is_for_nobody_else() {
        let folder = std::env::temp_dir().join(format!("bale-cli-{}", new_id()));
        fs::create_dir(&folder).unwrap();
        let (path, target) = (folder.join("url"), folder.join("target"));
        fs::write(&target, "another file").unwrap();
        symlink(&target, &path).unwrap();
        write_address(&path, "https://silo.example/a").unwrap();
        write_address(&path, "https://silo.example/b").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "https://silo.example/b");
        assert_eq!(fs::read_to_string(&target).unwrap(), "another file");
        let kept = fs::symlink_metadata(&path).unwrap();
        assert!(kept.is_file() && kept.permissions().mode() & 0o777 == 0o600);
        assert_eq!(
            fs::read_dir(&folder).unwrap().count(),
            2,
            "no file is left over"
        );
        assert!(new_private(&target).is_err());
        assert!(write_address(&folder.join("none/url"), "x").is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
