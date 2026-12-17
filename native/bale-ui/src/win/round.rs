//! Round pictures and retained focus visuals for the two profile pickers.
//! A surface belongs to its graphics device, so each page owns its own cache.

use super::gfx::{Drawn, Graphics, point};
use super::pictures::decode_now;
use super::text::{Font, Text};
use crate::log;
use crate::profiles::AvatarPicture;
use std::collections::HashMap;
use std::path::PathBuf;
use windows::UI::Composition::{ContainerVisual, SpriteVisual};
use windows_core::Result;
use windows_numerics::Vector2;

struct Slot {
    side: u32,
    image: SpriteVisual,
    fallback: Option<SpriteVisual>,
}

#[derive(Default)]
pub(super) struct Pictures {
    slots: HashMap<String, Vec<Slot>>,
    surfaces: HashMap<String, HashMap<u32, Option<Drawn>>>,
}

impl Pictures {
    pub fn loaded(&self, key: &str) -> bool {
        self.surfaces
            .get(key)
            .is_some_and(|sizes| sizes.values().any(Option::is_some))
    }

    pub fn begin(&mut self) {
        self.slots.clear();
    }

    pub fn add(
        &mut self,
        gfx: &Graphics,
        parent: &ContainerVisual,
        key: Option<&str>,
        side: f32,
        fallback: Option<SpriteVisual>,
    ) -> Result<()> {
        let Some(key) = key else { return Ok(()) };
        let image = gfx.compositor.CreateSpriteVisual()?;
        image.SetSize(Vector2 { X: side, Y: side })?;
        image.SetClip(&gfx.rounded_clip(side, side, side / 2.0)?)?;
        parent.Children()?.InsertAtTop(&image)?;
        self.slots.entry(key.to_owned()).or_default().push(Slot {
            side: side as u32,
            image,
            fallback,
        });
        Ok(())
    }

    pub fn finish(
        &mut self,
        gfx: &Graphics,
        files: &HashMap<String, Option<PathBuf>>,
    ) -> Result<()> {
        self.surfaces.retain(|key, sizes| {
            let Some(slots) = self.slots.get(key) else {
                return false;
            };
            sizes.retain(|size, _| slots.iter().any(|slot| slot.side == *size));
            true
        });
        for key in self.slots.keys() {
            if let Some(Some(path)) = files.get(key) {
                Self::paint(
                    gfx,
                    &self.slots[key],
                    self.surfaces.entry(key.clone()).or_default(),
                    path,
                )?;
            }
        }
        Ok(())
    }

    pub fn delivered(
        &mut self,
        gfx: &Graphics,
        key: &str,
        path: Option<&std::path::Path>,
    ) -> Result<()> {
        if let (Some(slots), Some(path)) = (self.slots.get(key), path) {
            Self::paint(
                gfx,
                slots,
                self.surfaces.entry(key.to_owned()).or_default(),
                path,
            )?;
        }
        Ok(())
    }

    fn paint(
        gfx: &Graphics,
        slots: &[Slot],
        sizes: &mut HashMap<u32, Option<Drawn>>,
        path: &std::path::Path,
    ) -> Result<()> {
        crate::profiles::prepare_sizes(
            sizes,
            slots.iter().map(|slot| slot.side),
            || std::fs::read(path).ok(),
            |bytes, side| from_bytes(gfx, bytes, side as f32),
        );
        for slot in slots {
            if let Some(drawn) = &sizes[&slot.side] {
                slot.image.SetBrush(&drawn.visual.Brush()?)?;
                if let Some(fallback) = &slot.fallback {
                    fallback.SetIsVisible(false)?;
                }
            }
        }
        Ok(())
    }
}

/// Both states are drawn at layout time. A move just toggles the affected layers.
pub(super) fn show<T: Copy + Eq>(
    layers: &[(T, bool, ContainerVisual)],
    focus: Option<T>,
) -> Result<()> {
    for (at, on, visual) in layers {
        let visible = (focus == Some(*at)) == *on;
        if visual.IsVisible()? != visible {
            visual.SetIsVisible(visible)?;
        }
    }
    Ok(())
}

/// The picture in the file at `path` (SVG or raster), `side` pixels square and cut round; none (logged) when it doesn't
/// read. Shared with the shell's bar and profile menu.
pub(super) fn round_picture(gfx: &Graphics, path: &std::path::Path, side: f32) -> Option<Drawn> {
    let bytes = std::fs::read(path).ok()?;
    from_bytes(gfx, &bytes, side)
}

fn from_bytes(gfx: &Graphics, bytes: &[u8], side: f32) -> Option<Drawn> {
    let svg = bytes
        .iter()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|&b| b == b'<');
    let drawn = if svg {
        gfx.svg(bytes, side as u32)
    } else {
        decode_now(bytes, (side as u32, side as u32))
            .map_err(|e| windows_core::Error::new(windows_core::HRESULT(-1), e))
            .and_then(|pixels| gfx.picture(&pixels))
    };
    match drawn {
        Ok(drawn) => {
            let clip = gfx.rounded_clip(side, side, side / 2.0).ok()?;
            drawn.visual.SetClip(&clip).ok()?;
            drawn.visual.SetSize(Vector2 { X: side, Y: side }).ok()?;
            Some(drawn)
        }
        Err(error) => {
            log::write(&format!("profile picture: {error}"));
            None
        }
    }
}

impl Pictures {
    pub fn profile(
        &mut self,
        gfx: &Graphics,
        parent: &ContainerVisual,
        spec: &AvatarPicture,
        [x, y, side, _]: [f32; 4],
        drawn: &mut Vec<Drawn>,
    ) -> Result<()> {
        self.begin();
        let cell = gfx.compositor.CreateContainerVisual()?;
        cell.SetOffset(point(x, y))?;
        let children = cell.Children()?;
        let fill = gfx.fill(spec.tint, side, side)?;
        fill.SetClip(&gfx.rounded_clip(side, side, side / 2.0)?)?;
        children.InsertAtTop(&fill)?;
        let mut files = HashMap::new();
        for (path, initial) in [(&spec.fill, false), (&spec.path, true)] {
            if initial && !spec.initial.is_empty() {
                let letter = gfx.text(&Text {
                    text: &spec.initial,
                    font: Font::Bold,
                    size: side / 3.0,
                    line: (side / 3.0 * 1.25).round(),
                    color: 0xFFFF_FFFF,
                    max_width: side,
                    max_lines: 1,
                    spacing: 0.0,
                })?;
                let rect = letter.rect()?;
                letter.place(
                    ((side - rect[2]) / 2.0).round(),
                    ((side - rect[3]) / 2.0).round(),
                )?;
                children.InsertAtTop(&letter.visual)?;
                drawn.push(letter);
            }
            if !path.is_empty() {
                self.add(gfx, &cell, Some(path), side, None)?;
                files.insert(path.clone(), Some(PathBuf::from(path)));
            }
        }
        self.finish(gfx, &files)?;
        parent.Children()?.InsertAtTop(&cell)?;
        Ok(())
    }
}
