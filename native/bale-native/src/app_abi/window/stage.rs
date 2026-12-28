//! The places in the window: two for whole screens, of which one is there only while it fades out, and in the shell's two more
//! for the page under its bar. All of it is in the host's units; a page turns them into its own pixels.
//!
//! From the back: what is behind a page, the page with its own bar and what stands over it, the shell's bar, and what a page
//! draws over the shell. The layer over everything has a container of its own (`overlays.rs`).

use ui::win::{ground, page_fade};
use windows::UI::Composition::{
    Compositor, ContainerVisual, SpriteVisual, Visual, VisualCollection,
};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

/// The window's size in the host's units, and how many pixels one of them is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
}

impl Size {
    /// In pixels.
    pub fn pixels(self) -> (f32, f32) {
        let pixels = |length: f32| (length * self.scale).round();
        (pixels(self.width), pixels(self.height))
    }

    fn units(self) -> Vector2 {
        Vector2 {
            X: self.width,
            Y: self.height,
        }
    }
}

/// A page's place.
pub struct PagePlace {
    pub app: u64,
    /// The drawn page's, or that of the failure in its place; None while nothing is open there.
    pub handle: Option<u64>,
    visual: ContainerVisual,
    ground: SpriteVisual,
    /// The accent's gradient, for a page that has it behind it.
    gradient: Option<SpriteVisual>,
    /// The page itself. In XAML's window, composition applies the opacity of a fade to each visual on its own, so its parts fade
    /// over each other; a `LayerVisual` around it changes nothing about that (measured on the Xbox, 2026-12-27). In a window
    /// without XAML the page fades as one picture.
    drawn: ContainerVisual,
}

impl PagePlace {
    pub fn new(compositor: &Compositor, app: u64, has_gradient: bool, size: Size) -> Result<Self> {
        let place = Self {
            app,
            handle: None,
            visual: compositor.CreateContainerVisual()?,
            ground: ground::plain(compositor, ui::layout::color::PAGE)?,
            gradient: has_gradient
                .then(|| compositor.CreateSpriteVisual())
                .transpose()?,
            drawn: compositor.CreateContainerVisual()?,
        };
        let parts = place.visual.Children()?;
        parts.InsertAtTop(&place.ground)?;
        if let Some(gradient) = &place.gradient {
            parts.InsertAtTop(gradient)?;
        }
        parts.InsertAtTop(&place.drawn)?;
        place.resize(size)?;
        Ok(place)
    }

    fn resize(&self, size: Size) -> Result<()> {
        let units = size.units();
        self.ground.SetSize(units)?;
        if let Some(gradient) = &self.gradient {
            gradient.SetSize(units)?;
        }
        Ok(())
    }

    /// Until it fades in.
    pub fn hide(&self) -> Result<()> {
        self.visual.SetOpacity(0.0)
    }

    pub fn gradient(&self) -> Option<&SpriteVisual> {
        self.gradient.as_ref()
    }

    /// An empty container for the page, in the place of what was drawn there.
    pub fn clear(&self) -> Result<ContainerVisual> {
        let drawn = self.drawn.Children()?;
        drawn.RemoveAll()?;
        let container = self.drawn.Compositor()?.CreateContainerVisual()?;
        drawn.InsertAtTop(&container)?;
        Ok(container)
    }
}

/// The shell's place, with those of the page under its bar.
pub struct ShellPlace {
    pub app: u64,
    /// The drawn bar's.
    pub handle: Option<u64>,
    visual: ContainerVisual,
    pages: ContainerVisual,
    pub bar: ContainerVisual,
    /// What the page draws over the bar ([`ShellPlace::clear_over`]).
    pub over: ContainerVisual,
    pub page: Option<PagePlace>,
    /// The page before, while it fades out.
    pub leaving: Option<PagePlace>,
}

impl ShellPlace {
    pub fn new(compositor: &Compositor, app: u64) -> Result<Self> {
        let place = Self {
            app,
            handle: None,
            visual: compositor.CreateContainerVisual()?,
            pages: compositor.CreateContainerVisual()?,
            bar: compositor.CreateContainerVisual()?,
            over: compositor.CreateContainerVisual()?,
            page: None,
            leaving: None,
        };
        let parts = place.visual.Children()?;
        for part in [&place.pages, &place.bar, &place.over] {
            parts.InsertAtTop(part)?;
        }
        Ok(place)
    }

    /// Puts a page under the bar, over the one that is there. That one leaves with the next [`ShellPlace::end_leaving`].
    pub fn put(&mut self, page: PagePlace) -> Result<()> {
        self.pages.Children()?.InsertAtTop(&page.visual)?;
        self.leaving = self.page.replace(page);
        Ok(())
    }

    /// The page before is not drawn any more. False: there was none.
    pub fn end_leaving(&mut self) -> Result<bool> {
        if let Some(page) = &self.page {
            page_fade::set(&page.visual.cast()?, 1.0)?;
        }
        let Some(left) = self.leaving.take() else {
            return Ok(false);
        };
        self.pages.Children()?.Remove(&left.visual)?;
        Ok(true)
    }

    pub fn clear_over(&self) -> Result<()> {
        self.over.Children()?.RemoveAll()
    }

    fn all_pages(&self) -> impl Iterator<Item = &PagePlace> {
        self.page.iter().chain(&self.leaving)
    }
}

pub enum ScreenPlace {
    Shell(Box<ShellPlace>),
    Page(Box<PagePlace>),
    /// The host's, once the player is there to be seen.
    Player(Option<Visual>),
}

impl ScreenPlace {
    /// What fades.
    fn visual(&self) -> Option<Visual> {
        match self {
            Self::Shell(shell) => shell.visual.cast().ok(),
            Self::Page(page) => page.visual.cast().ok(),
            Self::Player(visual) => visual.clone(),
        }
    }

    /// The page that the viewer looks at, under the bar or in its place.
    pub fn page(&self) -> Option<&PagePlace> {
        match self {
            Self::Shell(shell) => shell.page.as_ref(),
            Self::Page(page) => Some(page),
            Self::Player(_) => None,
        }
    }

    pub fn page_mut(&mut self) -> Option<&mut PagePlace> {
        match self {
            Self::Shell(shell) => shell.page.as_mut(),
            Self::Page(page) => Some(page),
            Self::Player(_) => None,
        }
    }

    fn all_pages(&self) -> Vec<&PagePlace> {
        match self {
            Self::Shell(shell) => shell.all_pages().collect(),
            Self::Page(page) => vec![page],
            Self::Player(_) => Vec::new(),
        }
    }
}

pub struct Stage {
    pub root: ContainerVisual,
    pub screen: Option<ScreenPlace>,
    /// The screen before, while it fades out.
    pub leaving: Option<ScreenPlace>,
}

impl Stage {
    pub fn new(root: ContainerVisual) -> Self {
        Self {
            root,
            screen: None,
            leaving: None,
        }
    }

    fn places(&self) -> Result<VisualCollection> {
        self.root.Children()
    }

    /// Puts a screen over the one that is there, which leaves with the next [`Stage::end_leaving`]. `is_seen` false: it is to
    /// fade in.
    pub fn put(&mut self, screen: ScreenPlace, is_seen: bool) -> Result<()> {
        // The player is the host's, and has its place there.
        if !matches!(screen, ScreenPlace::Player(_))
            && let Some(visual) = screen.visual()
        {
            page_fade::set(&visual, if is_seen { 1.0 } else { 0.0 })?;
            self.places()?.InsertAtTop(&visual)?;
        }
        self.leaving = self.screen.replace(screen);
        Ok(())
    }

    /// The screen before is not drawn any more, and comes back for its end.
    pub fn end_leaving(&mut self) -> Result<Option<ScreenPlace>> {
        if let Some(visual) = self.screen.as_ref().and_then(ScreenPlace::visual) {
            page_fade::set(&visual, 1.0)?;
        }
        let left = self.leaving.take();
        match &left {
            Some(ScreenPlace::Player(_)) | None => {}
            Some(left) => {
                if let Some(visual) = left.visual() {
                    self.places()?.Remove(&visual)?;
                }
            }
        }
        Ok(left)
    }

    pub fn shell(&self) -> Option<&ShellPlace> {
        match &self.screen {
            Some(ScreenPlace::Shell(shell)) => Some(shell),
            _ => None,
        }
    }

    /// A shell that fades out.
    pub fn leaving_shell(&self) -> Option<&ShellPlace> {
        match &self.leaving {
            Some(ScreenPlace::Shell(shell)) => Some(shell),
            _ => None,
        }
    }

    /// The player is there to be seen, in this visual of the host's. False: it isn't on screen any more.
    pub fn set_player(&mut self, visual: Visual) -> bool {
        let is_on_screen = self.has_player();
        if is_on_screen {
            self.screen = Some(ScreenPlace::Player(Some(visual)));
        }
        is_on_screen
    }

    pub fn shell_mut(&mut self) -> Option<&mut ShellPlace> {
        match &mut self.screen {
            Some(ScreenPlace::Shell(shell)) => Some(shell),
            _ => None,
        }
    }

    pub fn page(&self) -> Option<&PagePlace> {
        self.screen.as_ref()?.page()
    }

    pub fn page_mut(&mut self) -> Option<&mut PagePlace> {
        self.screen.as_mut()?.page_mut()
    }

    pub fn has_player(&self) -> bool {
        matches!(self.screen, Some(ScreenPlace::Player(_)))
    }

    /// What fades in and what fades out: whole screens, or the pages under the bar.
    pub fn fading(&self, is_under_bar: bool) -> (Option<Visual>, Option<Visual>) {
        if is_under_bar {
            let of = |page: Option<&PagePlace>| page?.visual.cast().ok();
            let shell = self.shell();
            let comes = shell.and_then(|shell| shell.page.as_ref());
            (
                of(comes),
                of(shell.and_then(|shell| shell.leaving.as_ref())),
            )
        } else {
            let of = |screen: &Option<ScreenPlace>| screen.as_ref().and_then(ScreenPlace::visual);
            (of(&self.screen), of(&self.leaving))
        }
    }

    /// Every page that is drawn, also while it fades out.
    pub fn all_pages(&self) -> Vec<&PagePlace> {
        let screens = self.screen.iter().chain(&self.leaving);
        screens.flat_map(ScreenPlace::all_pages).collect()
    }

    /// What is open on screen: a page and the shell's bar.
    pub fn handles(&self) -> Vec<u64> {
        let screens = self.screen.iter().chain(&self.leaving);
        let shells = screens.filter_map(|screen| match screen {
            ScreenPlace::Shell(shell) => shell.handle,
            _ => None,
        });
        let page = self.page().and_then(|page| page.handle);
        page.into_iter().chain(shells).collect()
    }

    pub fn resize(&self, size: Size) -> Result<()> {
        self.all_pages()
            .into_iter()
            .try_for_each(|page| page.resize(size))
    }
}
