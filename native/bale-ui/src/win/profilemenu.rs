//! The shell's profile menu (ShellPage ProfilePanel, ui-spec B.4 Profile menu), drawn from the host's model
//! (`crate::profile_menu`): the panel's shadow and surface, the header's avatar circle and initial, the profile and
//! server names, and the rows' icons, labels and the focused row's pill, in a slot inside the host's panel. The host
//! keeps focus, keys and actions on its own invisible rows, and the avatar's picture when there is one.
//!
//! Cost: nothing per frame. The menu shows and hides at once with the host's panel, as XAML's does; rows change state
//! at once, so a `set` that changed the layout draws again.

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::Result;

use super::gfx::{Drawn, Graphics, Shade};
use crate::cascade::Laid;
use crate::log;
use crate::profile_menu::{self, Model};

super::slot::page_slot!(MenuView);

pub type Content = Model;

pub struct MenuView {
    gfx: Graphics,
    root: ContainerVisual,
    window: (f32, f32),
    /// Physical pixels per epx, from the host (the slot is only the panel's size).
    scale: f32,
    content: Content,
    drawn: Vec<Drawn>,
    /// The header avatar's picture, kept while its file and size stay (one small texture).
    picture: Option<(String, u32, Drawn)>,
}

impl MenuView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        scale: f32,
        fonts: &std::path::Path,
    ) -> Result<Self> {
        Ok(Self {
            gfx: Graphics::new(compositor, fonts)?,
            root: root.clone(),
            window,
            scale,
            content: Content::default(),
            drawn: Vec::new(),
            picture: None,
        })
    }

    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        self.content = content;
        self.draw()
    }

    pub fn resize(&mut self, window: (f32, f32), scale: f32) -> Result<()> {
        if window != self.window || scale != self.scale {
            self.window = window;
            self.scale = scale;
            self.draw()?;
        }
        Ok(())
    }

    /// The slot's drawing surfaces and shadows, for the stats.
    pub fn memory(&self) -> super::system::Memory {
        self.gfx.memory()
    }

    pub fn recover(&mut self) {
        if self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the profile menu");
            if self.gfx.recreate_device().is_ok() {
                let _ = self.draw();
            }
        }
    }

    fn draw(&mut self) -> Result<()> {
        let children = self.root.Children()?;
        children.RemoveAll()?;
        self.drawn.clear();
        if self.content.style.width <= 0.0 {
            return Ok(());
        }
        let Laid { panels, pieces } = profile_menu::layout(&self.content);
        let (color, opacity, blur, y) = self.content.style.shadow;
        let shades: Vec<Shade> = if opacity > 0.0 {
            vec![Shade {
                color,
                opacity,
                blur,
                y,
            }]
        } else {
            Vec::new()
        };
        // The shadow's mask is the panel itself (ProfileShadowMask fills ProfileShadow).
        self.drawn = super::pieces::draw(
            &self.gfx,
            &children,
            self.scale,
            (&panels, &shades, 0.0),
            &pieces,
        )?;
        let path = self.content.picture.clone();
        if path.is_empty() {
            self.picture = None;
            return Ok(());
        }
        let [x, y, w, _] = self.content.avatar_rect();
        let side = (w * self.scale).round();
        let reuse = matches!(&self.picture, Some((p, s, _)) if *p == path && *s == side as u32);
        if !reuse {
            self.picture =
                super::avatars::round_picture(&self.gfx, std::path::Path::new(&path), side)
                    .map(|drawn| (path, side as u32, drawn));
        }
        if let Some((_, _, drawn)) = &self.picture {
            drawn.visual.SetOffset(super::gfx::point(
                (x * self.scale).round(),
                (y * self.scale).round(),
            ))?;
            children.InsertAtTop(&drawn.visual)?;
        }
        Ok(())
    }
}
