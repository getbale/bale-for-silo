//! The shell over the page on screen (`crate::shell_content`), from the bottom up: the bar, the offline pill in its row, the
//! Library and For You menus, the profile menu. Each but the pill is drawn by a slot of its own (`topbar`, `pieces`,
//! `profilemenu`), so that one that fails takes nothing else with it. A menu's slot is there while the menu is, and its
//! surfaces go with it.

use std::path::PathBuf;
use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows_core::{Interface, Result};

use super::gfx::point;
use super::motion::Motion;
use super::overlay::Surface;
#[cfg(feature = "debug-probes")]
use super::shell_stats;
use super::text::{Font, Text};
use super::{UiThread, pieces, profilemenu, topbar};
use crate::layout::{Layout, XBOX, color, scale_for};
use crate::offline_pill as pill;
use crate::shell_content::{self, Bar, Event, Menu, Profile};
use crate::toast::FADE_MS;
use crate::{bar_content, log};

super::slot::page_slot!(ShellView);

pub type Says = Arc<dyn Fn(Event) + Send + Sync>;

/// Where each part draws, in the window.
struct Places {
    bar: ContainerVisual,
    pill: ContainerVisual,
    menus: ContainerVisual,
    profile: ContainerVisual,
}

pub struct ShellView {
    compositor: Compositor,
    fonts: PathBuf,
    places: Places,
    window: (f32, f32),
    scale: f32,
    layout: Layout,
    ui: UiThread,
    says: Says,
    bar: Option<Bar>,
    menu: Option<Menu>,
    profile: Option<Profile>,
    /// The avatar's file; empty without one.
    picture: String,
    /// The viewer's accent, or the system's text colour in high contrast.
    mark: u32,
    pill: Option<Surface>,
    moves: Motion,
    is_offline: bool,
    /// A toast has the pill's place.
    has_toast: bool,
}

impl ShellView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: PathBuf,
        ui: UiThread,
        says: Says,
    ) -> Result<Self> {
        let place = || -> Result<ContainerVisual> {
            let container = compositor.CreateContainerVisual()?;
            root.Children()?.InsertAtTop(&container)?;
            Ok(container)
        };
        let view = Self {
            compositor: compositor.clone(),
            fonts,
            places: Places {
                bar: place()?,
                pill: place()?,
                menus: place()?,
                profile: place()?,
            },
            window,
            scale: scale_for(window, &XBOX),
            layout: Layout::new(XBOX),
            ui,
            says,
            bar: None,
            menu: None,
            profile: None,
            picture: String::new(),
            mark: color::ACCENT_FALLBACK,
            pill: None,
            moves: Motion::new(compositor)?,
            is_offline: false,
            has_toast: false,
        };
        view.places.pill.SetOpacity(0.0)?;
        view.put_in_place()?;
        Ok(view)
    }

    /// The bar's and the profile menu's boxes in the window: the slots draw from their corners.
    fn put_in_place(&self) -> Result<()> {
        let [bar_left, bar_top, ..] = bar_content::place(&self.layout);
        let [menu_left, menu_top] = shell_content::profile_place(&self.layout);
        for (container, left, top) in [
            (&self.places.bar, bar_left, bar_top),
            (&self.places.profile, menu_left, menu_top),
        ] {
            container.SetOffset(point(
                (left * self.scale).round(),
                (top * self.scale).round(),
            ))?;
        }
        Ok(())
    }

    /// Never inside a call to the drawn shell.
    fn say(&self, event: Event) {
        let says = Arc::clone(&self.says);
        self.ui.post(move || says(event));
    }

    // ---- The bar

    /// Draws the bar as it is now. One that isn't there is made first.
    pub fn set_bar(&mut self, bar: Bar) {
        self.bar = Some(bar);
        if topbar::installed() {
            self.draw_bar();
        } else {
            match self.open_bar() {
                Ok(()) => {
                    log::write("bar opened");
                    self.draw_bar();
                }
                Err(error) => {
                    #[cfg(feature = "debug-probes")]
                    shell_stats::failed(error.message());
                    log::write(&format!("no bar: {error}"));
                }
            }
            if topbar::installed() {
                #[cfg(feature = "debug-probes")]
                shell_stats::opened();
                self.say(Event::BarOpened);
            }
        }
        if !topbar::installed() {
            self.lose_bar();
        }
        if let Err(error) = self.draw_pill() {
            log::write(&format!("no offline pill: {error}"));
        }
    }

    fn open_bar(&self) -> Result<()> {
        #[cfg(feature = "debug-probes")]
        shell_stats::refuse()?;
        let [_, _, width, height] = bar_content::place(&self.layout);
        let size = (width * self.scale, height * self.scale);
        let view = topbar::BarView::new(
            &self.compositor,
            &self.places.bar,
            size,
            self.scale,
            &self.fonts,
        )?;
        topbar::install(view);
        Ok(())
    }

    fn draw_bar(&self) {
        let Some(bar) = &self.bar else {
            return;
        };
        topbar::with("bar", |view| {
            let content =
                bar_content::top_bar(&self.layout, bar, &self.picture, self.mark, &|text| {
                    view.measured(&self.layout, text)
                });
            view.set(content)
        });
    }

    /// There is no bar, and no menu without one.
    fn lose_bar(&mut self) {
        #[cfg(feature = "debug-probes")]
        shell_stats::is_down();
        topbar::uninstall();
        self.bar = None;
        _ = self.places.bar.Children().and_then(|all| all.RemoveAll());
        self.set_menu(None);
        self.free_menu();
        self.set_profile(None);
        self.say(Event::BarFailed);
    }

    /// Where a toast goes beside the avatar, in the window: the avatar, and the leftmost place the toast may reach.
    pub fn toast_room(&self) -> Option<([f32; 4], f32)> {
        let room = topbar::with("bar toast room", |view| Ok(view.toast_room()))??;
        Some(bar_content::in_window(&self.layout, room))
    }

    // ---- The menus

    /// The Library or For You menu as it is now, under its tab; None: it closes, and stays drawn until [`Self::free_menu`].
    pub fn set_menu(&mut self, menu: Option<Menu>) {
        self.menu = menu;
        let Some(menu) = &self.menu else {
            if pieces::installed() {
                pieces::with("menu closes", |view| view.set(pieces::Content::default()));
            }
            return;
        };
        if !pieces::installed() {
            let view = pieces::PiecesView::new(
                &self.compositor,
                &self.places.menus,
                self.window,
                self.scale,
                &self.fonts,
            );
            match view {
                Ok(view) => pieces::install(view),
                Err(error) => log::write(&format!("no menu: {error}")),
            }
        }
        let center = topbar::with("tab center", |view| Ok(view.tab_center(menu.tab))).flatten();
        let model = center.map(|center| {
            let center = self.layout.content_left + center;
            shell_content::menu_model(menu, center, self.window.0 / self.scale)
        });
        if let Some(model) = model {
            pieces::with("menu", |view| {
                view.set(pieces::Content { model, open: true })
            });
        }
        if !pieces::installed() {
            self.menu = None;
            self.say(Event::MenuFailed);
        }
    }

    /// The menu that closed has faded out: its surfaces go.
    pub fn free_menu(&mut self) {
        if self.menu.is_none() {
            pieces::uninstall();
            _ = self.places.menus.Children().and_then(|all| all.RemoveAll());
        }
    }

    /// The profile menu as it is now; None: it is gone at once.
    pub fn set_profile(&mut self, profile: Option<Profile>) {
        self.profile = profile;
        if self.profile.is_none() {
            self.free_profile();
            return;
        }
        if !profilemenu::installed() {
            let view = profilemenu::MenuView::new(
                &self.compositor,
                &self.places.profile,
                self.window,
                self.scale,
                &self.fonts,
            );
            match view {
                Ok(view) => profilemenu::install(view),
                Err(error) => log::write(&format!("no profile menu: {error}")),
            }
        }
        self.draw_profile();
        if !profilemenu::installed() {
            self.profile = None;
            self.free_profile();
            self.say(Event::MenuFailed);
        }
    }

    fn draw_profile(&self) {
        if let Some(profile) = &self.profile {
            let model = shell_content::profile_model(&self.layout, profile, &self.picture);
            profilemenu::with("profile menu", |view| view.set(model));
        }
    }

    fn free_profile(&self) {
        profilemenu::uninstall();
        _ = self
            .places
            .profile
            .Children()
            .and_then(|all| all.RemoveAll());
    }

    // ---- The offline pill

    pub fn set_offline(&mut self, is_offline: bool) -> Result<()> {
        self.is_offline = is_offline;
        self.show_pill()
    }

    /// A toast shows, or went. It has the pill's place, and the pill is away meanwhile.
    pub fn set_toast(&mut self, has_toast: bool) -> Result<()> {
        self.has_toast = has_toast;
        self.show_pill()
    }

    fn show_pill(&mut self) -> Result<()> {
        let is_shown = self.is_offline && !self.has_toast;
        if is_shown {
            if self.pill.is_none() {
                let surface = Surface::new(&self.compositor, &self.places.pill, &self.fonts)?;
                self.pill = Some(surface);
            }
            self.draw_pill()?;
        }
        let pill: Visual = self.places.pill.cast()?;
        let opacity = if is_shown { 1.0 } else { 0.0 };
        self.moves.fade(&pill, opacity, FADE_MS as u64)
    }

    /// Again after each change of the bar, whose tabs say how much room there is.
    fn draw_pill(&mut self) -> Result<()> {
        if !self.is_offline {
            return Ok(());
        }
        let limit = self.toast_room().map(|(_, limit)| limit);
        let Some(surface) = &mut self.pill else {
            return Ok(());
        };
        let advance = surface.advance(&Text {
            text: pill::TEXT,
            font: Font::Semibold,
            size: self.layout.body.size * self.scale,
            line: (bar_content::LINE * self.scale).round(),
            color: pill::INK,
            max_width: 0.0,
            max_lines: 1,
            spacing: 0.0,
        })?;
        let words = advance.ceil() / self.scale;
        surface.set(self.scale, pill::pieces(&self.layout, words, limit))
    }

    // ---- What every drawn page has

    /// The avatar's file, for the bar and the profile menu.
    pub fn set_picture(&mut self, path: Option<PathBuf>) {
        let path = path.map_or_else(String::new, |path| path.to_string_lossy().into_owned());
        if path != self.picture {
            self.picture = path;
            self.draw_bar();
            self.draw_profile();
        }
    }

    pub fn set_accent(&mut self, argb: u32) -> Result<()> {
        let mark = argb | 0xFF00_0000;
        if mark != self.mark {
            self.mark = mark;
            self.draw_bar();
        }
        Ok(())
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window == self.window {
            return Ok(());
        }
        self.window = window;
        self.scale = scale_for(window, &XBOX);
        self.put_in_place()?;
        let [_, _, width, height] = bar_content::place(&self.layout);
        let (bar, scale) = ((width * self.scale, height * self.scale), self.scale);
        topbar::with("bar resize", |view| view.resize(bar, scale));
        self.draw_bar();
        pieces::with("menu resize", |view| view.resize(window, scale));
        profilemenu::with("profile menu resize", |view| view.resize(window, scale));
        self.draw_pill()
    }

    /// Which part has focus is part of what is drawn.
    pub fn set_active(&mut self, _is_active: bool) -> Result<()> {
        Ok(())
    }

    /// The page under the bar gives back what the driver caches for both.
    pub fn trim(&self) {}

    pub fn check_device(&mut self) {
        topbar::with("bar check", |view| {
            view.recover();
            Ok(())
        });
        pieces::with("menu check", |view| {
            view.recover();
            Ok(())
        });
        profilemenu::with("profile menu check", |view| {
            view.recover();
            Ok(())
        });
        self.recover();
    }

    /// The pill has no slot that looks after it.
    pub fn recover(&mut self) {
        if self.pill.take().is_some() {
            _ = self.places.pill.Children().and_then(|all| all.RemoveAll());
            _ = self.show_pill();
        }
    }
}

impl Drop for ShellView {
    fn drop(&mut self) {
        topbar::uninstall();
        pieces::uninstall();
        profilemenu::uninstall();
    }
}

#[cfg(feature = "debug-probes")]
impl ShellView {
    /// The open bar ends as if it had failed.
    pub fn fail_bar(&mut self) {
        if topbar::installed() {
            shell_stats::failed("closed by rust-shell?fail=on".to_owned());
            self.lose_bar();
        }
    }

    pub fn bar(&self) -> Option<&Bar> {
        self.bar.as_ref()
    }

    pub fn menu(&self) -> Option<&Menu> {
        self.menu.as_ref()
    }

    pub fn profile(&self) -> Option<&Profile> {
        self.profile.as_ref()
    }

    pub fn profile_model(&self, profile: &Profile) -> crate::profile_menu::Model {
        shell_content::profile_model(&self.layout, profile, &self.picture)
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }
}
