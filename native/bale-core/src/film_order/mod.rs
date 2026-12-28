//! The order in which one mount of a film gets its parts and gives them up ([`FilmOrder`]), without knowing what the parts
//! are: whoever has them ([`Parts`]) does one step after another and says how it went. The film's own worker thread runs
//! all of it.
//!
//! - A film can be cancelled at any point ([`Cancel`]). The next step doesn't begin then, and a step that fails has not
//!   failed: the film is [`Failure::Cancelled`].
//! - Whatever a film got before it failed stays until it is closed.
//! - A close can't fail. A part that panics has gone, and the next one follows.

mod cancel;
mod failure;
mod shown;
mod turns;
pub mod watch;

use std::panic::{AssertUnwindSafe, catch_unwind};

pub use cancel::Cancel;
pub use failure::Failure;
pub use shown::{Asked, Shown};
pub use turns::{Turn, Turns};

/// Who reads the film.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadBy {
    /// FFmpegInteropX, from Bale's reader.
    Ffmpeg,
    /// FFmpegInteropX, from a library that hands it finished packets. If that can't, another mount goes without it.
    Packets,
    /// Windows' own reader, from Bale's.
    Windows,
}

/// One step of an opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    /// The film's bytes, or its packets.
    Reader(ReadBy),
    /// FFmpegInteropX opens the film.
    Source,
    /// Which of a Dolby Vision film's streams is the picture.
    BaseLayer,
    /// What streams there are, and who decodes them. Later that would have to wait for the source, which hands out
    /// samples from [`Self::Item`] on.
    Streams,
    /// Are these the decoders the plan was made for?
    Decoders,
    Item,
    /// Checks the decoded pictures, so before any of them can be asked for.
    OutputGuard,
    /// The device Media Foundation draws with. The source tells of it when it starts.
    RendererDevice,
    /// How far ahead the renderer asks for samples.
    Buffer,
    SystemControls,
    /// The engine opens the source at the film's place and shows its picture, paused.
    Engine,
    /// The base layer again, now as the engine's track.
    Picture,
    Sound,
    /// To the film's place, unless the source or the engine opened there.
    Place,
}

/// One step of a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closes {
    /// The renderer's device is held until everything that draws with it is closed.
    TakeRendererDevice,
    OutputGuard,
    /// The engine still reads the source, so it goes first. Sound and picture end here.
    Engine,
    SystemControls,
    /// Before what reads from it: a read that waits for a silent server would keep the source from closing for up to
    /// 30 seconds.
    Reader,
    /// The item has a media source of its own over FFmpegInteropX's stream source, which that doesn't close.
    Item,
    Source,
    /// What Windows holds of the reader.
    Streams,
    RendererDevice,
}

const FFMPEG: &[Opens] = &[
    Opens::Source,
    Opens::BaseLayer,
    Opens::Streams,
    Opens::Decoders,
    Opens::Item,
    Opens::OutputGuard,
    Opens::RendererDevice,
    Opens::Buffer,
    Opens::SystemControls,
    Opens::Engine,
    Opens::Picture,
    Opens::Sound,
    Opens::Place,
];

const WINDOWS: &[Opens] = &[
    Opens::SystemControls,
    Opens::Engine,
    Opens::Sound,
    Opens::Place,
];

/// At once: the viewer sees and hears no more of the film.
const ENDS: [Closes; 4] = [
    Closes::TakeRendererDevice,
    Closes::OutputGuard,
    Closes::Engine,
    Closes::SystemControls,
];

/// After the films that were closed before.
const FREES: [Closes; 5] = [
    Closes::Reader,
    Closes::Item,
    Closes::Source,
    Closes::Streams,
    Closes::RendererDevice,
];

/// The parts of one film. Each call does its step to the end.
pub trait Parts {
    fn open(&mut self, step: Opens) -> Result<(), Failure>;

    /// Does nothing for a part that never came.
    fn close(&mut self, step: Closes);

    /// The film's reader has found out that nothing follows its place: neither picture nor sound.
    fn has_no_media(&self) -> bool;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    New,
    HasReader,
    /// It has a picture, and takes play, pause and seeks.
    Open,
    Failed,
    Closed,
}

/// One mount of a film, from its reader to its close.
#[derive(Debug, Default)]
pub struct FilmOrder {
    phase: Phase,
}

impl FilmOrder {
    /// Opens the film's reader. Then the mount's clock is known, which its captions need before [`Self::open`]. Answers who
    /// reads the film: Bale's own reader takes the place of a packets' library that can't.
    pub fn read(
        &mut self,
        parts: &mut impl Parts,
        cancel: &Cancel,
        by: ReadBy,
    ) -> Result<ReadBy, Failure> {
        self.go(Phase::New, Phase::HasReader, || {
            let went = step(parts, cancel, Opens::Reader(by));
            match went {
                Err(failure) if by == ReadBy::Packets && failure != Failure::Cancelled => {
                    step(parts, cancel, Opens::Reader(ReadBy::Ffmpeg))?;
                    Ok(ReadBy::Ffmpeg)
                }
                // Its library looks for media before it answers. Bale's reader finds out while FFmpeg opens the film.
                Ok(()) if by == ReadBy::Packets && parts.has_no_media() => Err(Failure::EmptyTail),
                Ok(()) => Ok(by),
                Err(failure) => Err(failure),
            }
        })
    }

    /// Everything else, up to the paused first picture.
    pub fn open(
        &mut self,
        parts: &mut impl Parts,
        cancel: &Cancel,
        by: ReadBy,
    ) -> Result<(), Failure> {
        self.go(Phase::HasReader, Phase::Open, || {
            let steps = match by {
                ReadBy::Windows => WINDOWS,
                ReadBy::Ffmpeg | ReadBy::Packets => FFMPEG,
            };
            for &next in steps {
                step(parts, cancel, next).map_err(|failure| {
                    if next != Opens::Source || failure == Failure::Cancelled {
                        failure
                    } else if parts.has_no_media() {
                        // Segments without media have no streams that FFmpeg could open.
                        Failure::EmptyTail
                    } else if by == ReadBy::Packets {
                        // The library is only one way to the film, so this isn't the film's own failure.
                        Failure::PacketsRefused
                    } else {
                        failure
                    }
                })?;
            }
            // A film that was given up while its last step ran has not opened.
            still_wanted(cancel)
        })
    }

    pub fn is_open(&self) -> bool {
        self.phase == Phase::Open
    }

    /// Ends the film, whatever it has. Once, however often it is asked.
    pub fn close(&mut self, parts: &mut impl Parts, cancel: &Cancel, turn: Turn) {
        if std::mem::replace(&mut self.phase, Phase::Closed) == Phase::Closed {
            return;
        }
        cancel.cancel();
        close_all(parts, &ENDS);
        turn.wait();
        close_all(parts, &FREES);
    }

    fn go<T>(
        &mut self,
        from: Phase,
        to: Phase,
        work: impl FnOnce() -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        if self.phase != from {
            return Err(match self.phase {
                Phase::Closed => Failure::Cancelled,
                _ => Failure::OUT_OF_ORDER,
            });
        }
        let went = work();
        self.phase = if went.is_ok() { to } else { Phase::Failed };
        went
    }
}

fn still_wanted(cancel: &Cancel) -> Result<(), Failure> {
    if cancel.is_cancelled() {
        Err(Failure::Cancelled)
    } else {
        Ok(())
    }
}

fn step(parts: &mut impl Parts, cancel: &Cancel, step: Opens) -> Result<(), Failure> {
    still_wanted(cancel)?;
    let went = catch_unwind(AssertUnwindSafe(|| parts.open(step)));
    let went = went.unwrap_or(Err(Failure::Panicked));
    if went.is_err() {
        // Its reads were made to fail, so its error says nothing about the film.
        still_wanted(cancel)?;
    }
    went
}

fn close_all(parts: &mut impl Parts, steps: &[Closes]) {
    for &step in steps {
        let _ = catch_unwind(AssertUnwindSafe(|| parts.close(step)));
    }
}

#[cfg(test)]
mod tests;
