//! What the statistics and the debug server show of a film's streams.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bale_core::ffmpeginteropx_bindings::{DecoderEngine, FFmpegMediaSource};
use bale_core::film_opening::OwnDecoders;
use bale_core::film_streams::DecodedBy;

use super::shared::{Shared, lock};

/// What the source said last. It is only ever asked on the film's own threads (see `helper`).
#[derive(Default)]
pub struct Found {
    source: Option<FFmpegMediaSource>,
    /// The film was opened for rav1g.
    rav1g: bool,
    own: OwnDecoders,
    streams: Streams,
    /// A read waits for its turn.
    is_asked: Arc<AtomicBool>,
    #[cfg(feature = "debug-probes")]
    pub probes: super::probes::Probes,
}

/// The streams that play.
#[derive(Clone, Debug, Default)]
pub struct Streams {
    pub video: Option<Video>,
    pub audio: Option<Audio>,
}

#[derive(Clone, Debug)]
pub struct Video {
    pub codec: String,
    /// For people.
    pub decoder: &'static str,
    /// The wrapper's number for it, and for whether the console has a hardware decoder.
    #[cfg(feature = "debug-probes")]
    pub engine: i32,
    #[cfg(feature = "debug-probes")]
    pub hardware: i32,
    pub width: i32,
    pub height: i32,
    pub frames_per_second: f64,
    pub by: DecodedBy,
}

#[derive(Clone, Debug)]
pub struct Audio {
    pub codec: String,
    pub decoder: &'static str,
    pub channels: i32,
}

/// For the statistics, at most once a second.
pub struct Figures {
    pub streams: Streams,
    /// The library with packets, if it reads the film.
    pub packets: Option<String>,
    /// The last verdict on rav1g's pictures, and whether the graphics processor decodes them.
    #[cfg(feature = "debug-probes")]
    pub verdict: Option<&'static str>,
    #[cfg(feature = "debug-probes")]
    pub gpu_engine: Option<bool>,
    #[cfg(feature = "debug-probes")]
    pub probes: super::probes::Probes,
}

impl Streams {
    /// Takes the source's lock.
    pub fn read(
        source: &FFmpegMediaSource,
        rav1g: bool,
        own: OwnDecoders,
    ) -> windows_core::Result<Self> {
        let is_there = |error: windows_core::Error| {
            // The wrapper answers nothing at all when it has no such stream.
            if error.code().is_ok() {
                Ok(())
            } else {
                Err(error)
            }
        };
        let video = match source.CurrentVideoStream() {
            Err(error) => is_there(error).map(|()| None)?,
            Ok(stream) => {
                let engine = stream.DecoderEngine()?;
                let by = decoded_by(engine);
                Some(Video {
                    codec: stream.CodecName()?.to_string_lossy(),
                    decoder: by.name(rav1g),
                    #[cfg(feature = "debug-probes")]
                    engine: engine.0,
                    #[cfg(feature = "debug-probes")]
                    hardware: stream.HardwareDecoderStatus()?.0,
                    width: stream.PixelWidth()?,
                    height: stream.PixelHeight()?,
                    frames_per_second: stream.FramesPerSecond()?,
                    by,
                })
            }
        };
        let audio = match source.CurrentAudioStream() {
            Err(error) => is_there(error).map(|()| None)?,
            Ok(stream) => {
                let codec = stream.CodecName()?.to_string_lossy();
                let by = decoded_by(stream.DecoderEngine()?);
                Some(Audio {
                    decoder: by.audio_name(Some(&codec), own),
                    codec,
                    channels: stream.Channels()?,
                })
            }
        };
        Ok(Self { video, audio })
    }
}

impl Shared {
    /// The source has opened, and nothing asks it for samples yet: the one time when its streams can be read at once.
    pub fn found(&self, source: &FFmpegMediaSource, rav1g: bool, own: OwnDecoders) -> Streams {
        let streams = Streams::read(source, rav1g, own).unwrap_or_else(|error| {
            self.no_streams(&error);
            Streams::default()
        });
        let mut found = lock(&self.found);
        found.source = Some(source.clone());
        found.rav1g = rav1g;
        found.own = own;
        found.streams = streams.clone();
        streams
    }

    /// The source is about to close.
    pub fn forget_found(&self) {
        lock(&self.found).source = None;
    }

    /// Has the streams read again: decoders change once samples flow. Never waits.
    pub fn refresh(self: &Arc<Self>) {
        let (source, rav1g, own, is_asked) = {
            let found = lock(&self.found);
            let Some(source) = found.source.clone() else {
                return;
            };
            (source, found.rav1g, found.own, Arc::clone(&found.is_asked))
        };
        if is_asked.swap(true, Ordering::AcqRel) {
            return;
        }
        let (film, runs) = (Arc::downgrade(self), Arc::clone(&is_asked));
        let read = move || {
            runs.store(false, Ordering::Release);
            let streams = Streams::read(&source, rav1g, own);
            let Some(film) = film.upgrade() else { return };
            match streams {
                Ok(streams) => lock(&film.found).streams = streams,
                Err(error) => film.no_streams(&error),
            }
        };
        if !self.helper.run(read) {
            is_asked.store(false, Ordering::Release);
        }
    }

    fn no_streams(&self, error: &windows_core::Error) {
        let code = error.code().0;
        self.log(&format!(
            "player: FFmpeg stream snapshot unavailable (0x{code:08X})"
        ));
    }

    /// The last ones known. Asks for new ones, which the next call has.
    pub fn figures(self: &Arc<Self>) -> Figures {
        self.refresh();
        let reader = lock(&self.reader).clone();
        #[cfg(feature = "debug-probes")]
        let (verdict, gpu_engine) = self
            .with_guard(|guard| guard.rav1g())
            .unwrap_or((None, None));
        let found = lock(&self.found);
        Figures {
            streams: found.streams.clone(),
            packets: reader.and_then(|reader| reader.packets_state()),
            #[cfg(feature = "debug-probes")]
            verdict,
            #[cfg(feature = "debug-probes")]
            gpu_engine,
            #[cfg(feature = "debug-probes")]
            probes: found.probes.clone(),
        }
    }
}

pub fn decoded_by(engine: DecoderEngine) -> DecodedBy {
    match engine {
        DecoderEngine::SystemDecoder => DecodedBy::System,
        DecoderEngine::FFmpegSoftwareDecoder => DecodedBy::Software,
        DecoderEngine::FFmpegD3D11HardwareDecoder => DecodedBy::D3d11,
        _ => DecodedBy::Unknown,
    }
}
