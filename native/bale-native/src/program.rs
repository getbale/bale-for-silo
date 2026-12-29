//! Bale's window, player and console for a program in Rust (native/bale-xbox): what the C functions are for the app in C#, with
//! plain values instead of JSON and pointers. The program is the host behind it: it gives everything its place, says what the
//! system says, and does what it is asked for ([`WindowHost`], [`LayerHost`], [`PlayerHost`]).
//!
//! Everything is on the UI thread, but for [`window::is_away`]. A panic ends in here. An error is an HRESULT.

pub use crate::abi::app_abi::overlay_host::LayerHost;
pub use crate::abi::app_abi::window::host::WindowHost;
pub use crate::abi::player::host::{PlaceFacts, PlayerHost};

/// What the C functions answer with, as a result.
fn result(code: i32) -> Result<(), i32> {
    if code < 0 { Err(code) } else { Ok(()) }
}

/// The app's log (`bale_core::app_log`), for the program's own lines. From any thread, from its first line on.
pub mod log {
    use bale_core::app_log::Level;

    pub use crate::app_log::{info, install_panic_hook};

    pub fn error(line: &str) {
        crate::app_log::write(Level::Error, line);
    }
}

/// The debug server (`crate::debug_server`). This program has no C# side, so the tools that are still written in C# are missing.
#[cfg(feature = "debug-probes")]
pub mod debug {
    use crate::abi::debug_server;

    /// For a key that this player had no use for: a debug build's statistics have their own. True: it was one of theirs.
    pub use crate::abi::player::pane_key;

    /// Once the window is there, before its first page.
    pub fn start() -> Result<(), i32> {
        debug_server::start(None).map_err(|error| error.code().0)
    }

    /// Back, for `navlog`. `how`: from the system, or by which key.
    pub fn back(how: &str) {
        debug_server::notes::back(how);
    }
}

/// What this console is (`crate::console`).
pub mod console {
    use bale_core::calendar_calls::clock::Region;
    use ui::win::UiThread;

    use super::result;
    use crate::abi::console_abi::{bale_console_launched, begin as begin_with};
    use crate::console::{self, system::Windows};

    /// The first thing at the start, before any window. `wrapper`: FFmpegInteropX's version.
    pub fn begin(wrapper: String) -> Result<(), i32> {
        let ui = UiThread::current().map_err(|error| error.code().0)?;
        result(begin_with(Windows::of_program(ui), wrapper))
    }

    /// How the viewer's region writes a time, for [`Opening`](bale_app::player_host::Opening).
    pub fn clock() -> Region {
        console::here().map_or_else(Region::default, |console| console.times().clock.clone())
    }

    /// The window is there: its display is read, and the sound output followed from now on.
    pub fn launched() {
        bale_console_launched();
    }
}

/// The window with everything in it, but for the player.
pub mod window {
    use std::path::PathBuf;
    use std::rc::Rc;

    use bale_app::host::Told;
    use bale_app::overlays::host::Ask as LayerAsk;
    use bale_app::reading::Reading;
    use windows::UI::Composition::{Compositor, ContainerVisual};

    use super::{LayerHost, WindowHost};
    use crate::abi::E_UNEXPECTED;
    use crate::abi::app_abi::overlay_host::Host as LayerSide;
    use crate::abi::app_abi::overlays;
    use crate::abi::app_abi::window::host::Host;
    use crate::abi::app_abi::window::{from_host, reads};

    pub use crate::Reply;
    pub use crate::abi::app_abi::window::from_host::{
        Place, back, drops_key, focus, is_away, key, open_again, player_is_there, pressed, resized,
        system, tell,
    };
    pub use crate::abi::app_abi::window::keys::Done;

    /// Once, before anything else.
    pub fn open(place: Place, host: Rc<dyn WindowHost>) -> Result<(), i32> {
        from_host::open(place, Host::Program(host))
    }

    /// Gives what lies over everything its place: once, before the first page.
    pub fn open_layer(
        compositor: Compositor,
        container: ContainerVisual,
        assets: PathBuf,
        host: Rc<dyn LayerHost>,
    ) -> Result<(), i32> {
        let open = || overlays::open(compositor, container, assets, LayerSide::Program(host));
        let opened = overlays::guarded(open).ok_or(E_UNEXPECTED)?;
        opened.map_err(|error| error.code().0)
    }

    /// Tells that layer something, or asks it. None: it failed.
    pub fn ask_layer(ask: LayerAsk) -> Option<i64> {
        overlays::guarded(|| overlays::ask(ask))
    }

    /// A screen reader put this text in the field with the focus on this page.
    pub fn type_in_page(page: u64, text: String) {
        crate::abi::app_abi::tell(page, Told::FieldText { text });
    }

    /// What a screen reader finds now. None in the middle of a change.
    pub fn read<T>(read: impl FnOnce(&Reading) -> T) -> Option<T> {
        reads::read(read)
    }
}

/// The player's place, by the number of its visit.
pub mod player {
    use std::path::Path;
    use std::rc::Rc;

    use bale_app::player_host::Opening;
    use bale_core::player_subtitles::layout::Panel;
    use windows::UI::Composition::{Compositor, ContainerVisual};

    use super::{PlayerHost, result};
    use crate::abi::player::controls_abi::{
        KEY_DOWN, KEY_FIRST, KEY_MODIFIER, bale_player_focus, bale_player_key,
        bale_player_key_in_layer, bale_player_page_resized,
    };
    use crate::abi::player::error_screen::bale_player_resize_error;
    use crate::abi::player::from_host;
    use crate::abi::player::host::Host;
    use crate::abi::player::layer::{self, bale_player_resize};
    use crate::abi::player::subtitle_place::SubtitlePlace;
    use crate::abi::{E_INVALIDARG, Ground, S_FALSE, bale_ui_close, pixels};
    use crate::film;

    pub use crate::abi::player::from_host::{
        answered, left, loaded, open_error, resize_subtitles, resume, show_film, suspend,
    };

    /// A key, by the numbers that Windows has for it.
    #[derive(Clone, Copy, Debug)]
    pub struct Press {
        /// What it stands for.
        pub key: i32,
        /// The key itself.
        pub original: i32,
        pub is_down: bool,
        /// It went down now, and isn't held.
        pub is_first: bool,
    }

    impl Press {
        fn flags(self) -> u32 {
            let flag = |is_so, flag| if is_so { flag } else { 0 };
            flag(self.is_down, KEY_DOWN) | flag(self.is_first, KEY_FIRST)
        }
    }

    /// Opens the visit that the window made ready, and gives its number. `subtitles`: a visual over the film's, as large as the
    /// window, of this size. None: nothing was made ready.
    pub fn open(
        opening: Opening,
        host: Rc<dyn PlayerHost>,
        subtitles: ContainerVisual,
        size: Panel,
    ) -> Result<Option<u64>, i32> {
        let host = Host::of_program(host);
        from_host::open(opening, host, SubtitlePlace::in_visual(subtitles), size)
    }

    /// The film's picture has another size, in pixels.
    pub fn resize_film(film: u64, (width, height): (u32, u32)) {
        if let Some(film) = film::film(film) {
            film.resize(width, height);
        }
    }

    /// Opens the drawing of the controls in this container, and gives its handle, for [`close_controls`]. `size`: in units.
    pub fn open_controls(
        player: u64,
        compositor: Compositor,
        container: ContainerVisual,
        size: (f32, f32),
        scale: f32,
        assets: &Path,
    ) -> Result<u64, i32> {
        let ground = Ground {
            compositor,
            container,
            size: pixels(size.0, size.1, scale).ok_or(E_INVALIDARG)?,
            scale,
            assets,
        };
        layer::open(player, &ground, size)
    }

    pub fn close_controls(handle: u64) {
        bale_ui_close(handle, 0);
    }

    /// They have another size.
    pub fn resize_controls(player: u64, (width, height): (f32, f32), scale: f32) {
        bale_player_resize(player, width, height, scale);
    }

    /// The whole place has.
    pub fn resized(player: u64) {
        bale_player_page_resized(player);
    }

    /// The error's place has a size, or another one.
    pub fn resize_error(player: u64, (width, height): (f32, f32), scale: f32) -> Result<(), i32> {
        result(bale_player_resize_error(player, width, height, scale))
    }

    /// The controls got the keyboard's focus, or lost it.
    pub fn focus_controls(player: u64, has_focus: bool) {
        bale_player_focus(player, i32::from(has_focus));
    }

    /// A key, before whatever has the focus gets it. True: it goes no further. `has_modifier`: Control, Alt or the Windows key
    /// is held.
    pub fn key(player: u64, press: Press, has_modifier: bool) -> bool {
        let modifier = if has_modifier { KEY_MODIFIER } else { 0 };
        bale_player_key(player, press.key, press.flags() | modifier) == S_FALSE
    }

    /// The same for a key while the controls have the focus.
    pub fn key_in_controls(player: u64, press: Press) -> bool {
        bale_player_key_in_layer(player, press.key, press.original, press.flags()) == S_FALSE
    }
}

/// What the player's films leave in bale_gpu.dll.
pub mod films {
    use std::sync::OnceLock;
    #[cfg(feature = "debug-probes")]
    use std::sync::atomic::{AtomicU32, Ordering};

    use crate::gpu_layer::Export;
    use crate::gpu_library::{export, library};

    /// bale_gpu.dll's version of what is called here.
    const LIFECYCLE_ABI: u32 = 1;
    const E_NOINTERFACE: i32 = 0x8000_4002_u32.cast_signed();

    /// The devices and caches that nobody uses go back to the system. The answer is an HRESULT.
    pub fn trim() -> i32 {
        static TRIM: OnceLock<Option<unsafe extern "C" fn() -> i32>> = OnceLock::new();
        let found = TRIM.get_or_init(|| {
            let library = library(c"bale_gpu_lifecycle_abi_version", LIFECYCLE_ABI).ok()?;
            let trim = export(library, c"bale_gpu_trim")?;
            // SAFETY: bale_gpu.dll's function of that name, in the version that takes nothing and answers a number.
            Some(unsafe { std::mem::transmute::<Export, unsafe extern "C" fn() -> i32>(trim) })
        });
        // SAFETY: a function of a library that stays loaded; it may be called at any time.
        found.map_or(E_NOINTERFACE, |trim| unsafe { trim() })
    }

    #[cfg(feature = "debug-probes")]
    static IDLE_RELEASES: AtomicU32 = AtomicU32::new(0);

    /// The program gave back what no film uses.
    #[cfg(feature = "debug-probes")]
    pub fn note_idle_release() {
        IDLE_RELEASES.fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(feature = "debug-probes")]
    pub fn idle_releases() -> u32 {
        IDLE_RELEASES.load(Ordering::Relaxed)
    }

    /// How often devices were trimmed so far, and how many of Bale's own there are.
    #[cfg(feature = "debug-probes")]
    pub fn counts() -> Option<(u64, u32)> {
        let library = library(c"bale_gpu_lifecycle_abi_version", LIFECYCLE_ABI).ok()?;
        let trimmed = export(library, c"bale_gpu_trimmed_count")?;
        let devices = export(library, c"bale_gpu_device_count")?;
        // SAFETY: bale_gpu.dll's functions of these names, in the version that takes nothing and answers a number.
        unsafe {
            let trimmed = std::mem::transmute::<Export, unsafe extern "C" fn() -> u64>(trimmed);
            let devices = std::mem::transmute::<Export, unsafe extern "C" fn() -> u32>(devices);
            Some((trimmed(), devices()))
        }
    }
}
