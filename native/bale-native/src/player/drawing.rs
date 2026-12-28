//! The drawn layer as the face uses it. A drawing that fails is told to the face, which takes the layer down.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use bale_app::player_face::drawing::{Drawing, Layer, Pressed};
use bale_app::player_host::{Ask, Layer as PageLayer};
use ui::overlay::Piece;
use ui::player::At;
use ui::player_content::{Content, Progress};
use ui::shelf::Shelf;
use ui::win::player::{self, PlayerView};
use windows_core::Result;

use super::super::{E_HANDLE, E_UNEXPECTED, Kind, OK, bale_ui_focus, bale_ui_key, page};
use super::host::Host;
use crate::Reply;
#[cfg(feature = "debug-probes")]
use crate::abi::debug_server;

/// The layer that is open, for as long as the player is.
#[derive(Default)]
pub struct LayerState {
    /// The drawn page's number; 0 for none.
    handle: Cell<u64>,
    /// In the host's units.
    size: Cell<(f64, f64)>,
    has_failed: Cell<bool>,
    /// The keys whose press came to it. A release alone began elsewhere, and isn't its own.
    pressed: RefCell<HashSet<i32>>,
}

impl LayerState {
    pub fn handle(&self) -> Option<u64> {
        Some(self.handle.get()).filter(|handle| *handle != 0)
    }

    pub fn opened(&self, handle: u64, size: (f64, f64)) {
        self.handle.set(handle);
        self.size.set(size);
        self.has_failed.set(false);
        self.pressed.borrow_mut().clear();
    }

    pub fn resized(&self, size: (f64, f64)) {
        self.size.set(size);
    }

    /// False: a release of a press that the layer never got.
    fn accepts(&self, key: i32, is_down: bool) -> bool {
        let mut pressed = self.pressed.borrow_mut();
        if is_down {
            pressed.insert(key);
            true
        } else {
            pressed.remove(&key)
        }
    }

    fn check(&self, result: i32) {
        if result < 0 {
            self.has_failed.set(true);
        }
    }
}

/// The layer during one call into the face.
pub struct Drawn {
    host: Host,
    state: Rc<LayerState>,
}

impl Drawn {
    pub fn new(host: Host, state: Rc<LayerState>) -> Self {
        Self { host, state }
    }

    /// Changes the drawing. None: there is none, or it failed.
    fn on<T>(&self, what: &str, work: impl FnOnce(&mut PlayerView) -> Result<T>) -> Option<T> {
        let mut done = None;
        let result = page(self.state.handle.get(), what, |open| {
            if open.kind != Kind::Player {
                return E_HANDLE;
            }
            done = player::with(what, work);
            if done.is_some() { OK } else { E_UNEXPECTED }
        });
        self.state.check(result);
        done
    }
}

impl Drawing for Drawn {
    fn open(&mut self) -> Layer {
        if self.is_open() {
            return Layer::Open;
        }
        self.state.handle.set(0);
        #[cfg(feature = "debug-probes")]
        if debug_server::stage::fails_player() {
            return Layer::Failed;
        }
        match PageLayer::from(self.host.ask(&Ask::OpenLayer)) {
            PageLayer::Open if self.is_open() => Layer::New,
            PageLayer::NoRoom => Layer::NoRoom,
            PageLayer::Open | PageLayer::Failed => Layer::Failed,
        }
    }

    fn is_open(&self) -> bool {
        let handle = self.state.handle();
        handle.is_some_and(|handle| page(handle, "player", |_| OK) == OK)
    }

    fn close(&mut self) {
        if self.state.handle.replace(0) != 0 {
            self.host.ask(&Ask::CloseLayer);
        }
    }

    fn has_failed(&mut self) -> bool {
        self.state.has_failed.take()
    }

    fn size(&self) -> (f64, f64) {
        self.state.size.get()
    }

    fn measure(&mut self, text: &str, size: f32, weight: u32, wraps: Option<(f32, f32)>) -> f64 {
        if text.is_empty() {
            return 0.0;
        }
        let (width, line) = wraps.unwrap_or((0.0, size * 1.21));
        let measured = self.on("measure", |view| {
            view.measure(text, size, weight, width, line)
        });
        measured.map_or(0.0, f64::from)
    }

    fn set_controls(&mut self, content: Content) {
        self.on("player", |view| view.set(content));
    }

    fn set_progress(&mut self, progress: Progress) {
        self.on("progress", |view| view.progress(progress));
    }

    fn show_controls(&mut self, is_shown: bool) {
        self.on("show", |view| view.set_visible(is_shown));
    }

    fn focus(&mut self, at: At) {
        self.on("focus", |view| view.focus(at));
    }

    fn set_active(&mut self, is_active: bool) {
        if let Some(handle) = self.state.handle() {
            self.state
                .check(bale_ui_focus(handle, i32::from(is_active)));
        }
    }

    fn set_overlay(&mut self, parts: Vec<Vec<Piece>>) {
        self.on("overlay", |view| view.set_overlay(parts));
    }

    fn set_shelf(&mut self, shelf: Option<Shelf>) {
        self.on("shelf", |view| view.set_shelf(shelf));
    }

    fn set_shelf_picture(&mut self, key: &str, path: Option<PathBuf>) {
        self.on("shelf picture", |view| view.shelf_picture(key, path));
    }

    fn key(&mut self, key: i32, is_down: bool, is_repeat: bool) -> Pressed {
        let Some(handle) = self.state.handle() else {
            return Pressed::NotTaken;
        };
        if !self.state.accepts(key, is_down) {
            return Pressed::NotTaken;
        }
        let reply = bale_ui_key(handle, key, i32::from(is_down), i32::from(is_repeat));
        self.state.check(reply);
        match reply {
            taken if taken == Reply::Handled as i32 => Pressed::Taken,
            up if up == Reply::LeaveUp as i32 => Pressed::LeavesUp,
            back if back == Reply::LeaveBack as i32 => Pressed::LeavesBack,
            _ => Pressed::NotTaken,
        }
    }
}
