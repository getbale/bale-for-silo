//! What the host hears of a film, in the shape it goes over the C ABI in.

use std::ffi::c_void;

use bale_core::film_order::Failure;
use bale_core::film_order::watch::Runs;

#[cfg(all(windows, feature = "debug-probes"))]
use super::probes::FrameObserver;

/// Something happened to the film.
pub enum News {
    /// Its bytes can be read, and its clock begins at `starts_at` player seconds.
    ReaderOpened {
        starts_at: f64,
    },
    /// It has a picture and is paused. `subtitles`: the streams of subtitles whose decoder opened.
    Opened {
        subtitles: Vec<i32>,
        is_rav1g: bool,
    },
    /// It didn't open. `was_engine`: everything up to the engine did.
    NotOpened {
        failure: Failure,
        was_engine: bool,
    },
    /// The engine can't go on with an open film.
    Broke,
    /// The film's decoded pictures aren't what its plan promised, and none of them was shown.
    WrongPicture,
    Runs(Runs),
    PictureSize,
    /// On the performance counter's clock, in seconds.
    WaitBegan(f64),
    WaitEnded(f64),
    SeekLanded,
    SeekRefused(i32),
    Ended,
    Button(Button),
    Audio(Picked),
    #[cfg(all(windows, feature = "debug-probes"))]
    Observes(FrameObserver),
}

/// A button of the system's media controls.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Play = 1,
    Pause = 2,
    Forward = 3,
    Back = 4,
}

/// What became of the viewer's pick of an audio track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    /// It plays. `is_fed`: Media Foundation doesn't know of it.
    Plays {
        is_fed: bool,
    },
    /// The film has to be opened once more to play it. `from` plays until then.
    Reopens {
        from: usize,
    },
    Failed(Failure),
}

/// C# declares it again (Native/Film.cs in Bale.Core).
#[repr(C)]
pub struct Notice {
    pub film: u64,
    pub kind: i32,
    /// Which failure, button or state.
    pub detail: i32,
    /// An HRESULT, or 0.
    pub code: i32,
    pub flags: u32,
    pub value: f64,
    /// `count` stream numbers, or bytes of text. Borrowed for the call.
    pub data: *const c_void,
    /// Without `data`: the track that plays until the film opens again.
    pub count: usize,
    /// The host's from now on.
    pub handle: *mut c_void,
}

const _: () = assert!(size_of::<Notice>() == 56);

const NETWORK: u32 = 1;
const DECODER: u32 = 2;
const WAS_ENGINE: u32 = 4;
const RAV1G: u32 = 1;
const FED: u32 = 1;

/// The engine's own word when it fails while it plays says no more.
const FAILED: i32 = 0x8000_4005_u32.cast_signed();

impl News {
    /// Hands the host this news of the film with this number.
    pub fn give(self, film: u64, host: extern "C" fn(*const Notice)) {
        let mut notice = Notice {
            film,
            kind: self.kind(),
            detail: 0,
            code: 0,
            flags: 0,
            value: 0.0,
            data: std::ptr::null(),
            count: 0,
            handle: std::ptr::null_mut(),
        };
        // Lives as long as the call that borrows it.
        let streams: Vec<i32>;
        match self {
            Self::ReaderOpened { starts_at } => notice.value = starts_at,
            Self::Opened {
                subtitles,
                is_rav1g,
            } => {
                streams = subtitles;
                (notice.data, notice.count) = (streams.as_ptr().cast(), streams.len());
                notice.flags = flag(is_rav1g, RAV1G);
            }
            Self::NotOpened {
                failure,
                was_engine,
            } => {
                notice.fails(failure);
                notice.flags |= flag(was_engine, WAS_ENGINE);
            }
            Self::Broke => (notice.code, notice.flags) = (FAILED, DECODER),
            Self::Runs(runs) => notice.detail = runs as i32,
            Self::WaitBegan(at) | Self::WaitEnded(at) => notice.value = at,
            Self::SeekRefused(code) => notice.code = code,
            Self::Button(button) => notice.detail = button as i32,
            Self::Audio(Picked::Plays { is_fed }) => notice.flags = flag(is_fed, FED),
            Self::Audio(Picked::Reopens { from }) => notice.count = from,
            Self::Audio(Picked::Failed(failure)) => notice.fails(failure),
            Self::WrongPicture | Self::PictureSize | Self::SeekLanded | Self::Ended => {}
            #[cfg(all(windows, feature = "debug-probes"))]
            Self::Observes(observer) => notice.handle = observer.into_raw(),
        }
        host(&raw const notice);
    }

    fn kind(&self) -> i32 {
        match self {
            Self::ReaderOpened { .. } => 1,
            Self::Opened { .. } => 2,
            Self::NotOpened { .. } => 3,
            Self::Broke => 4,
            Self::WrongPicture => 5,
            Self::Runs(_) => 6,
            Self::PictureSize => 7,
            Self::WaitBegan(_) => 8,
            Self::WaitEnded(_) => 9,
            Self::SeekLanded => 10,
            Self::SeekRefused(_) => 11,
            Self::Ended => 12,
            Self::Button(_) => 13,
            Self::Audio(Picked::Plays { .. }) => 14,
            Self::Audio(Picked::Reopens { .. }) => 15,
            Self::Audio(Picked::Failed(_)) => 16,
            #[cfg(all(windows, feature = "debug-probes"))]
            Self::Observes(_) => 17,
        }
    }
}

fn flag(is_set: bool, flag: u32) -> u32 {
    if is_set { flag } else { 0 }
}

impl Notice {
    fn fails(&mut self, failure: Failure) {
        self.code = failure.hresult();
        self.flags |= flag(failure.is_network(), NETWORK);
        self.detail = match failure {
            Failure::Cancelled => 1,
            Failure::RangeRefused => 2,
            Failure::EmptyTail => 3,
            Failure::PacketsRefused => 4,
            Failure::Unplayable(reason) => {
                (self.data, self.count) = (reason.as_ptr().cast(), reason.len());
                5
            }
            Failure::Audio {
                decoder_unsupported,
            } => {
                self.flags |= flag(decoder_unsupported, DECODER);
                6
            }
            Failure::Refused { .. } => 7,
            Failure::Engine { .. } => 8,
            Failure::Panicked => 9,
        };
    }
}

#[cfg(test)]
#[path = "notice_tests.rs"]
mod tests;
