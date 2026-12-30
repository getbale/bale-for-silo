//! FFmpegInteropX's source for a film: from Bale's reader to the item that the engine plays.

use std::sync::Arc;

use bale_core::ffmpeginteropx_bindings::FFmpegMediaSource;
use bale_core::film_opening::{FfmpegSource, MediaOptions};
use bale_core::film_order::Failure;
use bale_core::film_streams::{DecodedBy, Decoders, FoundVideo, SourceAudio};
use bale_core::winrt_stream;
use bale_core::winrt_video_output_guard::Handle as OutputGuard;
use windows::Foundation::TimeSpan;
use windows::Storage::Streams::{IInputStream, IRandomAccessStream, InMemoryRandomAccessStream};
use windows_core::{Interface, Result};

use super::config;
use super::device::DeviceHold;
use super::figures::decoded_by;
use super::notice::News;
use super::parts::{FilmParts, NOT_NOW, Wants, refused};

/// Windows' own view of the film's reader.
pub enum Bytes {
    Anywhere(IRandomAccessStream),
    /// Only forwards.
    Forward(IInputStream),
}

impl Bytes {
    pub fn close(self) -> Result<()> {
        match self {
            Self::Anywhere(stream) => stream.Close(),
            Self::Forward(stream) => stream.Close(),
        }
    }
}

impl FilmParts {
    /// The reader as Windows takes it.
    pub fn make_bytes(&self) -> std::result::Result<Bytes, Failure> {
        let reader = self.reader().ok_or(NOT_NOW)?;
        if let Some(file) = reader.file() {
            let stream = winrt_stream::create(Arc::clone(file));
            // SAFETY: null, or a new random access stream whose one reference is ours.
            let stream = (!stream.is_null())
                .then(|| unsafe { IRandomAccessStream::from_raw(stream) })
                .ok_or(NOT_NOW)?;
            return Ok(Bytes::Anywhere(stream));
        }
        if let Some(forward) = reader.forward() {
            let stream = winrt_stream::create_progressive(Arc::clone(forward));
            // SAFETY: null, or a new input stream whose one reference is ours.
            let stream = (!stream.is_null())
                .then(|| unsafe { IInputStream::from_raw(stream) })
                .ok_or(NOT_NOW)?;
            return Ok(Bytes::Forward(stream));
        }
        // FFmpegInteropX wants something to open, and never reads it when it takes packets.
        let nothing = InMemoryRandomAccessStream::new().and_then(|stream| stream.cast());
        Ok(Bytes::Anywhere(nothing.map_err(refused)?))
    }

    pub fn open_source(&mut self, wants: &Wants) -> std::result::Result<(), Failure> {
        let film = Arc::clone(&self.film);
        let plan = plan(wants)?;
        self.bytes = Some(self.make_bytes()?);
        film.log("player: FFmpeg before create stream");
        for line in plan.decoder_line.iter().chain(&plan.settings_lines) {
            film.log(line);
        }
        no_raw_log();
        if let Some(reason) = plan.refused {
            return Err(Failure::Unplayable(reason));
        }
        let mut options = self.options(wants, plan);
        let is_from_packets = self.read_film_packets(wants, plan, &mut options)?;
        let config = config::of(&plan.settings, &options).map_err(refused)?;
        #[cfg(feature = "debug-probes")]
        self.tell_tuning(wants, &config);
        for line in &plan.lines {
            film.log(line);
        }
        let opening = match self.bytes.as_ref().ok_or(NOT_NOW)? {
            Bytes::Anywhere(stream) => FFmpegMediaSource::CreateFromStreamAsync(stream, &config),
            Bytes::Forward(stream) => {
                FFmpegMediaSource::CreateFromInputStreamAsync(stream, &config)
            }
        };
        // Only FFmpeg itself can end this: a cancel makes the reads fail that it waits for.
        let source = opening.and_then(|opening| opening.join());
        if let (Err(error), true) = (&source, is_from_packets) {
            // Only one way to the film: this isn't the film's own failure.
            film.log(&format!(
                "player: film packets can't be opened hr=0x{:08X}",
                error.code().0
            ));
            return Err(Failure::PacketsRefused);
        }
        self.source = Some(source.map_err(refused)?);
        Ok(())
    }

    /// The settings' own options, and who takes the subtitles, the captions and the packets.
    fn options(&self, wants: &Wants, plan: &FfmpegSource) -> MediaOptions {
        let mut options = plan.settings.options.clone();
        if let Some((stream, token)) = wants.subtitles {
            options.draw_subtitles(Some(stream), token);
            wants.question.hand_subtitle_packets(&mut options);
        }
        options.hand_captions(wants.captions);
        let packets = self.reader().map(|reader| reader.packets());
        if let (Some(source), Some(functions)) = (packets, self.packet_functions())
            && !source.is_null()
        {
            options.read_packets(functions.0 as u64, source as u64);
        }
        options
    }

    /// The film's packets state neither a language nor a title.
    pub fn has_unnamed_tracks(&self) -> bool {
        let reader = self.reader();
        let file = reader.as_ref().and_then(|reader| reader.file());
        file.is_some_and(|file| file.packet_status().is_some())
    }

    pub fn source(&self) -> std::result::Result<&FFmpegMediaSource, Failure> {
        self.source.as_ref().ok_or(NOT_NOW)
    }

    /// The numbers of the video streams, best first.
    pub fn video_streams(&self) -> std::result::Result<Vec<i32>, Failure> {
        let videos = videos(self.source()?).map_err(refused)?;
        Ok(videos.iter().map(|video| video.stream).collect())
    }

    pub fn find_base_layer(&mut self, wants: &Wants) -> std::result::Result<(), Failure> {
        if !wants.opening.route.dolby_vision7_base_layer {
            return Ok(());
        }
        let streams = self.video_streams()?;
        let index = bale_core::dolby_vision7::base_layer_track_index(&streams, wants.file.videos)
            .map_err(Failure::Unplayable)?;
        self.base_layer = Some(streams[index]);
        Ok(())
    }

    pub fn read_streams(&mut self, wants: &Wants) -> std::result::Result<(), Failure> {
        let plan = plan(wants)?;
        let streams = (self.film).found(self.source()?, plan.rav1g, plan.own_decoders);
        // The wrapper has no word of its own for rav1g. A source that can't have it falls back to dav1d as it opens.
        let by = streams.video.map(|video| video.by);
        self.is_rav1g = plan.rav1g && by == Some(DecodedBy::D3d11);
        if self.is_rav1g {
            self.film.has_rav1g();
        }
        Ok(())
    }

    pub fn check_decoders(&mut self, wants: &Wants) -> std::result::Result<(), Failure> {
        let rav1g = plan(wants)?.rav1g;
        let source = self.source()?;
        let current = source.CurrentVideoStream();
        let decoders = Decoders {
            route: &wants.opening.route,
            rav1g,
            overrides: wants.question.overrides.as_ref(),
            videos: &videos(source).map_err(refused)?,
            current: current.and_then(|stream| stream.StreamIndex()).ok(),
        };
        decoders.check().map_err(Failure::Unplayable)?;
        if rav1g {
            let used = if self.is_rav1g {
                "rav1g"
            } else {
                "dav1d (rav1g fell back at open)"
            };
            self.film.log(&format!("player: AV1 open used {used}"));
        }
        Ok(())
    }

    /// From here on the source hands out samples to whoever asks.
    pub fn make_item(&mut self) -> std::result::Result<(), Failure> {
        self.film.log("player: FFmpeg stream created; before item");
        let source = self.source()?;
        let item = source.CreateMediaPlaybackItem().map_err(refused)?;
        let samples = source.GetMediaStreamSource().ok();
        (self.item, self.samples) = (Some(item), samples);
        Ok(())
    }

    pub fn guard_output(&mut self, wants: &Wants) -> std::result::Result<(), Failure> {
        let Some(guard) = &plan(wants)?.guard else {
            return Ok(());
        };
        let film = Arc::downgrade(&self.film);
        let failed = move || {
            if let Some(film) = film.upgrade() {
                film.tell(News::WrongPicture);
            }
        };
        let guard = OutputGuard::new(self.source()?, guard, self.base_layer, failed);
        self.film.set_guard(guard.map_err(refused)?);
        Ok(())
    }

    pub fn hold_device(&mut self) -> std::result::Result<(), Failure> {
        if let Some(samples) = &self.samples {
            let hold = DeviceHold::new(&self.film, samples).map_err(refused)?;
            self.device_hold = Some(hold);
        }
        #[cfg(feature = "debug-probes")]
        self.watch_format();
        Ok(())
    }

    /// FFmpegInteropX asks for no buffer at all, so that the renderer fetches frames only 0.3 seconds ahead.
    pub fn set_buffer(&mut self, wants: &Wants) -> std::result::Result<(), Failure> {
        let Some(buffer_ms) = plan(wants)?.buffer_ms else {
            return Ok(());
        };
        let Some(samples) = &self.samples else {
            self.film
                .log("player: FFmpeg MediaStreamSource unavailable; BufferTime setting skipped");
            return Ok(());
        };
        const MILLISECOND: i64 = 10_000;
        let buffer = TimeSpan {
            Duration: i64::from(buffer_ms) * MILLISECOND,
        };
        samples.SetBufferTime(buffer).map_err(refused)?;
        self.film.log(&format!(
            "player: FFmpeg MediaStreamSource BufferTime={buffer_ms} ms"
        ));
        Ok(())
    }

    /// The streams of subtitles whose decoder opened: no other hands over pictures.
    pub fn subtitle_streams(&self, wants: &Wants) -> std::result::Result<Vec<i32>, Failure> {
        if wants.subtitles.is_none() {
            return Ok(Vec::new());
        }
        let read = || -> Result<Vec<i32>> {
            let streams = self.source.as_ref().map(|source| source.SubtitleStreams());
            let streams = streams.transpose()?.into_iter().flatten();
            streams.map(|stream| stream.StreamIndex()).collect()
        };
        read().map_err(refused)
    }
}

/// How FFmpegInteropX opens the film.
pub fn plan(wants: &Wants) -> std::result::Result<&FfmpegSource, Failure> {
    wants.opening.source.as_ref().ok_or(NOT_NOW)
}

fn videos(source: &FFmpegMediaSource) -> Result<Vec<FoundVideo>> {
    let streams = source.VideoStreams()?.into_iter();
    let video = |stream: bale_core::ffmpeginteropx_bindings::VideoStreamInfo| {
        Ok(FoundVideo {
            stream: stream.StreamIndex()?,
            codec: Some(stream.CodecName()?.to_string_lossy()),
            by: decoded_by(stream.DecoderEngine()?),
        })
    };
    streams.map(video).collect()
}

/// The audio tracks in the engine's order. An empty text is one all the same: the engine's own doesn't take its place.
pub fn audio_tracks(source: &FFmpegMediaSource, is_unnamed: bool) -> Result<Vec<SourceAudio>> {
    let streams = source.AudioStreams()?.into_iter();
    let audio = |stream: bale_core::ffmpeginteropx_bindings::AudioStreamInfo| {
        Ok(SourceAudio {
            stream: stream.StreamIndex()?,
            language: Some(stream.Language()?.to_string_lossy()),
            codec: Some(stream.CodecName()?.to_string_lossy()),
            channels: Some(stream.Channels()?.into()),
            name: Some(stream.Name()?.to_string_lossy()),
            by: decoded_by(stream.DecoderEngine()?),
            is_unnamed,
        })
    };
    streams.map(audio).collect()
}

/// FFmpeg's own lines can hold the film's address. The debug server's builds have a log of their own that leaves those out.
fn no_raw_log() {
    #[cfg(not(feature = "debug-probes"))]
    {
        use bale_core::ffmpeginteropx_bindings::{FFmpegInteropLogging, ILogProvider};
        let _ = FFmpegInteropLogging::SetLogProvider(None::<&ILogProvider>);
    }
}
