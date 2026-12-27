//! How the shell is drawn over the page on screen (`ui::win::shell`), and what the host tells of Back.

use std::path::PathBuf;

use bale_app::shell::{Draw, Drawn, Shell};
use ui::win::UiThread;
use ui::win::shell::{self, ShellView};
use windows_core::Result;

use super::super::{Host, Kind};
use super::run;
use super::screens::{Says, Screen, View};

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
        shell::install(Self::new(
            &host.compositor,
            &host.root,
            host.size,
            host.assets.join("Fonts"),
            UiThread::current()?,
            says,
        )?);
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

/// Back, for the shell that stands over the page on screen. 1: it took it. The host asks twice: first of all, where an open
/// menu closes, and once the page under the bar had no use for it (`is_first` 0). `has_focus`: that page has the
/// host's focus.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_back(app: u64, is_first: i32, has_focus: i32) -> i32 {
    i32::from(run::back(app, is_first != 0, has_focus != 0))
}

/// The debug server's `rust-shell`: whether there is a bar, what it and its menus show, and what they take. `app`: the shell.
/// Give the text back to `bale_ui_free`.
///
/// # Safety
/// `stats` and `length` are writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_shell_stats(
    app: u64,
    stats: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    let keys = run::with(app, |page| page.description()).unwrap_or_default();
    let keys = keys.lines().next().unwrap_or_default();
    // SAFETY: the caller's promise.
    unsafe { super::give(stats, length, || Some(ui::win::shell_stats::stats(keys))) }
}

/// `rust-shell?fail=on`: the bar ends and no other opens until this is off again.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_shell_fail(is_on: i32) {
    ui::win::shell_stats::set_failing(is_on != 0);
}
