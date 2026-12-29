//! The folder of every poster, still, logo, photo and backdrop.

use bale_core::picture_folder;

use super::Console;

impl Console {
    /// Once, before the first page. The folder is kept under its size, the files that nobody used for longest first, on a thread
    /// of its own.
    pub(super) fn open_pictures(&self) {
        if self.system.picture_folder().is_ok_and(picture_folder::open) {
            picture_folder::trim();
        } else {
            self.log("Pictures: the cache folder can't be used");
        }
    }
}
