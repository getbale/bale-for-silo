//! A film that only pretends: it writes down each step and does what the test tells it to.

mod cancelling;
mod closing;
mod failures;
mod opening;
mod shown;
mod watch;

use std::sync::Arc;

use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Did {
    Open(Opens),
    Close(Closes),
}

/// What happens in one step.
#[derive(Clone, Copy)]
enum Twist {
    Fails(Failure),
    Panics,
    /// Somebody gives the film up during the step, which goes well all the same.
    IsGivenUp,
    /// The same, and the step fails because its reads were ended.
    IsCutOff,
}

struct Film {
    did: Vec<Did>,
    twists: Vec<(Did, Twist)>,
    has_no_media: bool,
    cancel: Arc<Cancel>,
}

impl Film {
    fn new() -> Self {
        Self {
            did: Vec::new(),
            twists: Vec::new(),
            has_no_media: false,
            cancel: Arc::default(),
        }
    }

    fn with(step: Opens, twist: Twist) -> Self {
        let mut film = Self::new();
        film.twists.push((Did::Open(step), twist));
        film
    }

    fn does(&mut self, step: Did) -> Result<(), Failure> {
        self.did.push(step);
        let twist = self.twists.iter().find(|(at, _)| *at == step);
        match twist.map(|(_, twist)| *twist) {
            None => Ok(()),
            Some(Twist::Fails(failure)) => Err(failure),
            Some(Twist::Panics) => std::panic::resume_unwind(Box::new("pretended")),
            Some(Twist::IsGivenUp) => {
                self.cancel.cancel();
                Ok(())
            }
            Some(Twist::IsCutOff) => {
                self.cancel.cancel();
                Err(Failure::refused(-1))
            }
        }
    }

    /// Reader and film. The order is given back, so that a test can close it.
    fn plays(&mut self, by: ReadBy) -> (FilmOrder, Result<(), Failure>) {
        let cancel = self.cancel.clone();
        let mut order = FilmOrder::default();
        let went = order
            .read(self, &cancel, by)
            .and_then(|by| order.open(self, &cancel, by));
        (order, went)
    }

    fn closes(&mut self, order: &mut FilmOrder) -> Vec<Closes> {
        self.did.clear();
        let cancel = self.cancel.clone();
        order.close(self, &cancel, Arc::new(Turns::default()).take());
        let closed = self.did.iter().map(|did| match did {
            Did::Close(step) => *step,
            Did::Open(step) => panic!("{step:?} opened during a close"),
        });
        closed.collect()
    }

    fn opened(&self) -> Vec<Opens> {
        let steps = self.did.iter().filter_map(|did| match did {
            Did::Open(step) => Some(*step),
            Did::Close(_) => None,
        });
        steps.collect()
    }
}

impl Parts for Film {
    fn open(&mut self, step: Opens) -> Result<(), Failure> {
        self.does(Did::Open(step))
    }

    fn close(&mut self, step: Closes) {
        let _ = self.does(Did::Close(step));
    }

    fn has_no_media(&self) -> bool {
        self.has_no_media
    }
}

/// The old player's order (`MountPlanAsync`, `MountEngineAsync`, `OnMediaOpened`).
fn whole(by: ReadBy) -> Vec<Opens> {
    let mut steps = vec![Opens::Reader(by)];
    if by != ReadBy::Windows {
        steps.extend([
            Opens::Source,
            Opens::BaseLayer,
            Opens::Streams,
            Opens::Decoders,
            Opens::Item,
            Opens::OutputGuard,
            Opens::RendererDevice,
            Opens::Buffer,
        ]);
    }
    steps.extend([Opens::SystemControls, Opens::Engine]);
    if by != ReadBy::Windows {
        steps.push(Opens::Picture);
    }
    steps.extend([Opens::Sound, Opens::Place]);
    steps
}

/// `DisposeMount`'s.
const CLOSING: [Closes; 9] = [
    Closes::TakeRendererDevice,
    Closes::OutputGuard,
    Closes::Engine,
    Closes::SystemControls,
    Closes::Reader,
    Closes::Item,
    Closes::Source,
    Closes::Streams,
    Closes::RendererDevice,
];

const READERS: [ReadBy; 3] = [ReadBy::Ffmpeg, ReadBy::Packets, ReadBy::Windows];
