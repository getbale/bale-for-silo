//! How the shell is drawn over the page on screen (`ui::win::shell`).

use std::path::PathBuf;

use bale_app::shell::{Draw, Drawn, Shell};
use ui::win::UiThread;
use ui::win::shell::{self, ShellView};
use windows_core::Result;

use super::overlays;
use super::screens::{Says, Screen, View};
use crate::drawn_page::{Host, Kind};

impl Screen for Shell {
    type View = ShellView;

    /// It has none.
    fn title(&self) -> String {
        String::new()
    }

    fn draw(view: &mut ShellView, draw: Draw) -> Result<()> {
        match draw {
            Draw::Bar(bar) => view.set_bar(bar),
            Draw::Menu(menu) => view.set_menu(menu),
            Draw::MenuGone => view.free_menu(),
            Draw::Profile(profile) => view.set_profile(profile),
            Draw::Offline(is_offline) => view.set_offline(is_offline)?,
        }
        Ok(())
    }
}

impl View for ShellView {
    type Told = Drawn;
    const KIND: Kind = Kind::Shell;

    fn install(host: &Host, _title: String, says: Says<Drawn>) -> Result<()> {
        let mut view = Self::new(
            &host.compositor,
            &host.root,
            host.size,
            host.assets.join("Fonts"),
            UiThread::current()?,
            says,
        )?;
        view.set_toast(overlays::has_toast())?;
        shell::install(view);
        Ok(())
    }

    fn with<T>(what: &str, work: impl FnOnce(&mut Self) -> Result<T>) -> Option<T> {
        shell::with(what, work)
    }

    /// Only the avatar has one.
    fn picture(&mut self, _key: &str, path: Option<PathBuf>, _cached: bool) -> Result<()> {
        self.set_picture(path);
        Ok(())
    }
}
