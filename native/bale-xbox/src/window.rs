//! The window's places: everything that is drawn is in one of them. What is in them, and when, is `bale_native::program`'s.
//!
//! All of it is in the units of the app in C#, of which a TV is 960 wide: the root turns them into the window's own.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use bale_app::navigation::Event;
use bale_app::program::drawing::{Do, Drawing};
use bale_app::program::focus::Focus;
use bale_app::program::keys::Keys;
use bale_app::program::leaves::Leaves;
use bale_app::program::pages::Pages;
use bale_app::program::resources::Resources;
use bale_native::program::window as pages;
use ui::layout::{self, color};
use windows::ApplicationModel::Package;
use windows::Graphics::Display::DisplayInformation;
use windows::UI::Composition::{CompositionTarget, Compositor, ContainerVisual, SpriteVisual};
use windows::UI::Core::CoreWindow;
use windows_core::Result;
use windows_numerics::{Vector2, Vector3};

use crate::player::Player;
use crate::{failure, host, log, players};

/// How large the window is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    /// In units.
    pub units: (f32, f32),
    /// The pixels of one unit.
    pub scale: f32,
    /// The window's own length of a unit: the same, while the system scales nothing.
    pub length: f32,
}

impl Size {
    pub fn vector(self) -> Vector2 {
        Vector2 {
            X: self.units.0,
            Y: self.units.1,
        }
    }
}

pub struct Window {
    core: CoreWindow,
    pub display: DisplayInformation,
    pub compositor: Compositor,
    /// Dropping it takes everything off the screen.
    _target: CompositionTarget,
    root: ContainerVisual,
    ground: SpriteVisual,
    /// Players that were left, which still fade out under what is on screen now.
    pub left_players: ContainerVisual,
    pages: ContainerVisual,
    pub player: ContainerVisual,
    over: ContainerVisual,
    /// The app's own files.
    pub assets: PathBuf,
    pub drawing: RefCell<Drawing>,
    pub on_screen: RefCell<Pages>,
    pub focus: RefCell<Focus>,
    pub keys: RefCell<Keys>,
    pub leaves: RefCell<Leaves>,
    /// From the moment it begins to fade in until it begins to fade out.
    pub current_player: RefCell<Option<Rc<Player>>>,
    /// They still fade out, the first to be left first.
    pub fading_players: RefCell<VecDeque<Rc<Player>>>,
    pub resources: RefCell<Resources>,
}

thread_local! {
    static WINDOW: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) };
}

/// Nothing of it is borrowed for longer than a line: whoever is asked something may ask back.
pub fn window() -> Option<Rc<Window>> {
    WINDOW.with_borrow(Clone::clone)
}

impl Window {
    /// Once, at the first start.
    pub fn create(core: &CoreWindow) -> Result<()> {
        let compositor = Compositor::new()?;
        let root = compositor.CreateContainerVisual()?;
        let target = compositor.CreateTargetForCurrentView()?;
        target.SetRoot(&root)?;
        let ground = ui::win::ground::plain(&compositor, color::PAGE)?;
        let place = || compositor.CreateContainerVisual();
        let window = Self {
            core: core.clone(),
            display: DisplayInformation::GetForCurrentView()?,
            _target: target,
            ground,
            left_players: place()?,
            pages: place()?,
            player: place()?,
            over: place()?,
            assets: assets()?,
            drawing: RefCell::default(),
            on_screen: RefCell::default(),
            focus: RefCell::default(),
            keys: RefCell::default(),
            leaves: RefCell::default(),
            current_player: RefCell::default(),
            fading_players: RefCell::default(),
            resources: RefCell::default(),
            root,
            compositor,
        };
        // From the back to the front.
        let places = window.root.Children()?;
        places.InsertAtTop(&window.ground)?;
        for place in [
            &window.left_players,
            &window.pages,
            &window.player,
            &window.over,
        ] {
            places.InsertAtTop(place)?;
        }
        WINDOW.set(Some(Rc::new(window)));
        Ok(())
    }

    /// None: it has none yet.
    pub fn size(&self) -> Option<Size> {
        let measured = || {
            let bounds = self.core.Bounds()?;
            Result::Ok((bounds.Width, bounds.Height, self.raw_scale()))
        };
        let (width, height, raw) = log::or_say("the window's size", measured())?;
        if width < 1.0 || height < 1.0 {
            return None;
        }
        let pixels = ((width * raw).round(), (height * raw).round());
        let scale = layout::scale_for(pixels, &layout::XBOX);
        Some(Size {
            units: (pixels.0 / scale, pixels.1 / scale),
            scale,
            length: scale / raw,
        })
    }

    /// The pixels of one of the window's own units: 1, unless the system scales the window after all.
    fn raw_scale(&self) -> f32 {
        let raw = self.display.RawPixelsPerViewPixel();
        raw.map_or(1.0, |raw| raw as f32).max(0.1)
    }

    fn lay_out(&self, size: Size) -> Result<()> {
        self.root.SetScale(Vector3 {
            X: size.length,
            Y: size.length,
            Z: 1.0,
        })?;
        self.ground.SetSize(size.vector())
    }

    fn open(self: &Rc<Self>) {
        let is_open = self.try_open();
        self.drawing.borrow_mut().opened(is_open);
        if !is_open {
            failure::update();
            return;
        }
        let layer = pages::open_layer(
            self.compositor.clone(),
            self.over.clone(),
            self.assets.clone(),
            Rc::new(host::Layer),
        );
        if let Err(hr) = layer {
            log::failed_with("over the pages", hr);
        }
        log::write("start: the first page");
        tell(Event::Start);
    }

    fn try_open(&self) -> bool {
        let Some(size) = self.size() else {
            return false;
        };
        log::write(&format!("the window: {:?} at {}", size.units, size.scale));
        log::or_say("the window's place", self.lay_out(size));
        let place = pages::Place {
            compositor: self.compositor.clone(),
            container: self.pages.clone(),
            size: size.units,
            scale: size.scale,
            assets: self.assets.clone(),
        };
        let opened = pages::open(place, Rc::new(host::Pages));
        opened
            .inspect_err(|hr| log::failed_with("the window", *hr))
            .is_ok()
    }

    fn resize(&self) {
        let Some(size) = self.size() else {
            return;
        };
        log::write(&format!("the window: {:?} at {}", size.units, size.scale));
        log::or_say("the window's place", self.lay_out(size));
        if let Err(hr) = pages::resized(size.units, size.scale) {
            log::failed_with("the window: size", hr);
        }
        players::resized(size);
    }

    pub fn does(self: &Rc<Self>, what: Do) {
        match what {
            Do::Nothing => {}
            Do::Open => self.open(),
            Do::Resize => self.resize(),
            Do::OpenAgain => pages::open_again(),
        }
    }
}

fn assets() -> Result<PathBuf> {
    let package = Package::Current()?.InstalledLocation()?.Path()?;
    Ok(PathBuf::from(package.to_os_string()).join("Assets"))
}

/// Opens the first page, once the window has a size.
pub fn start() {
    if let Some(window) = window() {
        let has_size = window.size().is_some();
        let next = window.drawing.borrow_mut().start(has_size);
        window.does(next);
    }
}

pub fn resized() {
    if let Some(window) = window() {
        let next = window.drawing.borrow().resized();
        // Without a size it has nothing to open yet.
        if window.size().is_some() {
            window.does(next);
        }
    }
}

/// Something happened that the way between the pages follows.
pub fn tell(event: Event) {
    let is_open = window().is_some_and(|window| window.drawing.borrow().is_open());
    if is_open && let Err(hr) = pages::tell(event) {
        log::failed_with("the window: event", hr);
    }
}
