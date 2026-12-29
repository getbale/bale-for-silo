//! What the player's place consists of, and how large each part is. The film fills the place with a picture as large as the
//! screen; everything else is as large as the place itself.

#[cfg(test)]
mod tests;

/// The parts, from the back to the front, over a black ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Film,
    /// Under everything of the player's own.
    Subtitles,
    Controls,
    /// Over the controls: it is there even when nothing of them can be drawn.
    Error,
}

pub const PARTS: [Part; 4] = [Part::Film, Part::Subtitles, Part::Controls, Part::Error];

/// The size of a film's picture in pixels: the screen's, or the window's while that isn't known.
pub fn picture((width, height): (u32, u32), window: (f32, f32)) -> (u32, u32) {
    if width > 0 && height > 0 && window.0 > 0.0 && window.1 > 0.0 {
        return (width, height);
    }
    let pixels = |length: f32| length.round().max(1.0) as u32;
    (pixels(window.0), pixels(window.1))
}

/// The place's size in units, and the pixels of one of them.
pub type Size = ((f32, f32), f32);

/// What is in the place now.
#[derive(Debug, Default)]
pub struct Place {
    /// The film that shows.
    film: Option<u64>,
    /// The controls have had their part: from then on it can be shown, and have the focus.
    has_controls: bool,
    /// The error's part is there, and the size that it was drawn with last.
    error: Option<Option<Size>>,
}

impl Place {
    #[cfg(test)]
    pub fn film(&self) -> Option<u64> {
        self.film
    }

    pub fn show_film(&mut self, film: u64) {
        self.film = Some(film);
    }

    /// False: another one shows by now, or none.
    pub fn hide_film(&mut self, film: u64) -> bool {
        let is_this = self.film == Some(film);
        if is_this {
            self.film = None;
        }
        is_this
    }

    pub fn has_controls(&self) -> bool {
        self.has_controls
    }

    pub fn controls_come(&mut self) {
        self.has_controls = true;
    }

    pub fn error_comes(&mut self) {
        self.error = Some(None);
    }

    pub fn error_goes(&mut self) {
        self.error = None;
    }

    /// The size to draw the error with: once it is there, and again when the place has another one.
    pub fn error_size(&mut self, size: Size) -> Option<Size> {
        let drawn = self.error.as_mut()?;
        if drawn.replace(size) == Some(size) {
            return None;
        }
        Some(size)
    }
}
