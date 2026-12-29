//! Which audio track plays. The engine and FFmpegInteropX list the film's tracks in an order of their own, and the
//! server's catalog in the container's, so each choice goes over the streams' numbers.

use super::decoders::DecodedBy;
use super::engine_track::EngineTrack;
use crate::audio_selection::{MountedTrack, SelectionFailed, resolve_index};
use crate::film_opening::reopens_for_dolby;
use crate::film_order::Failure;
use crate::models::AudioTrack;
use crate::route::audio_track_index;

/// A track as FFmpegInteropX describes it, in the same order as the engine's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceAudio {
    pub stream: i32,
    pub language: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<i64>,
    pub name: Option<String>,
    pub by: DecodedBy,
    /// The film comes as packets, which have neither a language nor a title: whatever is said of either is made up.
    pub is_unnamed: bool,
}

/// What there is to choose from.
#[derive(Clone, Copy, Debug)]
pub struct Heard<'a> {
    pub engine: &'a [EngineTrack],
    /// None: Windows reads the film.
    pub source: Option<&'a [SourceAudio]>,
    /// The track that FFmpegInteropX feeds into the engine's selected one. The engine doesn't know of it.
    pub fed: Option<usize>,
}

/// What the plan wants to hear.
#[derive(Clone, Copy, Debug)]
pub enum Wanted<'a> {
    /// A track of the file itself, by its place in the catalog.
    Original {
        planned: Option<i64>,
        catalog: Option<&'a [AudioTrack]>,
    },
    /// The server made a stream of its own with the track in it.
    Package {
        ordinal: Option<i64>,
        /// The file has audio, so there is one track.
        has_audio: bool,
    },
}

/// The film's first track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpeningAudio {
    /// None: the film has none, or plays the right one already.
    pub select: Option<usize>,
    /// It has to be that one then, or the film can't play.
    pub is_certain: bool,
}

/// How the viewer's pick comes to play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// It plays already.
    Plays,
    /// FFmpegInteropX may feed it into the track that plays, so that Media Foundation needn't restart. `ordinal` is its
    /// place among the container's audio streams. If it can't, [`unfed`] says what follows.
    Feed { index: usize, ordinal: i32 },
    /// The engine selects it.
    Select { index: usize },
    /// Media Foundation would never get out of that switch: the film opens once more, on this track. `from` plays until then.
    Reopen { from: usize },
}

impl Heard<'_> {
    fn playing(&self) -> Option<usize> {
        let selected = || self.engine.iter().position(|track| track.is_selected);
        self.fed.or_else(selected)
    }

    /// Both lists as one, or the failure of lists that don't fit.
    fn mounted(&self) -> Result<Vec<MountedTrack>, Failure> {
        let source = self.source;
        if source.is_some_and(|source| source.len() != self.engine.len()) {
            return Err(UNKNOWN_TRACK);
        }
        let track = |(index, engine): (usize, &EngineTrack)| {
            let source = source.map(|source| &source[index]);
            if let Some(source) = source.filter(|source| source.is_unnamed) {
                return MountedTrack {
                    stream_index: Some(source.stream),
                    language: None,
                    codec: source.codec.clone().or(engine.codec.clone()),
                    channels: source.channels.or(engine.channels),
                    embedded_title: None,
                    decodable: true,
                };
            }
            let tag = engine.language_tag();
            let language = tag.or(source.map_or(engine.language.as_ref(), |s| s.language.as_ref()));
            MountedTrack {
                stream_index: source.map(|source| source.stream),
                language: language.cloned(),
                codec: source
                    .and_then(|s| s.codec.clone())
                    .or(engine.codec.clone()),
                channels: source.and_then(|s| s.channels).or(engine.channels),
                // Windows may make up a name of the language.
                embedded_title: source.and_then(|s| s.name.clone()).or(engine.name.clone()),
                decodable: true,
            }
        };
        Ok(self.engine.iter().enumerate().map(track).collect())
    }

    fn of_catalog(
        &self,
        planned: Option<i64>,
        catalog: Option<&[AudioTrack]>,
    ) -> Result<(Option<usize>, Vec<MountedTrack>), Failure> {
        let mounted = self.mounted()?;
        let index = resolve_index(planned, catalog, &mounted, self.source.is_some());
        let index = index.map_err(
            |SelectionFailed {
                 decoder_unsupported,
             }| Failure::Audio {
                decoder_unsupported,
            },
        )?;
        Ok((usize::try_from(index).ok(), mounted))
    }

    /// The pick by a switch of Media Foundation's, or not at all.
    fn switches(&self, index: usize, mounted: &[MountedTrack]) -> Pick {
        let by = self.source.map(|source| source[index].by);
        let codec = mounted[index].codec.as_deref();
        let is_stuck = reopens_for_dolby(codec, by == Some(DecodedBy::System));
        match self.playing() {
            Some(from) if is_stuck => Pick::Reopen { from },
            _ => Pick::Select { index },
        }
    }
}

const UNKNOWN_TRACK: Failure = Failure::Audio {
    decoder_unsupported: false,
};

/// The track the film opens with. The source may have been asked for it already, and selecting it again at the film's
/// start would make Media Foundation seek forever.
pub fn opening_track(heard: Heard<'_>, wanted: Wanted<'_>) -> Result<OpeningAudio, Failure> {
    let (index, is_certain) = match wanted {
        Wanted::Original { planned, catalog } => {
            let (index, _) = heard.of_catalog(planned, catalog)?;
            (index.filter(|index| heard.playing() != Some(*index)), true)
        }
        Wanted::Package { ordinal, has_audio } => {
            let Some(source) = heard.source else {
                return Ok(OpeningAudio {
                    select: None,
                    is_certain: false,
                });
            };
            if source.len() != heard.engine.len() {
                return Err(Failure::Unplayable(
                    "The planned audio tracks could not be mapped.",
                ));
            }
            // FFmpeg may leave out a track that it can't decode, and the server's order must not shift by that.
            let streams: Vec<i32> = source.iter().map(|track| track.stream).collect();
            let index = audio_track_index(ordinal, &streams, has_audio.then_some(1));
            let index = index.map_err(Failure::Unplayable)?;
            (usize::try_from(index).ok(), false)
        }
    };
    Ok(OpeningAudio {
        select: index,
        is_certain,
    })
}

/// How the viewer's `planned` track comes to play. `feeds`: the film was opened so that tracks can be fed;
/// `reopens`: Dolby on Windows' decoder is opened again rather than switched to.
pub fn pick(
    heard: Heard<'_>,
    planned: i64,
    catalog: Option<&[AudioTrack]>,
    feeds: bool,
    reopens: bool,
) -> Result<Pick, Failure> {
    let (index, mounted) = heard.of_catalog(Some(planned), catalog)?;
    let index = index.ok_or(UNKNOWN_TRACK)?;
    if heard.playing() == Some(index) {
        return Ok(Pick::Plays);
    }
    if feeds && let Some(source) = heard.source {
        let stream = source[index].stream;
        let before = source.iter().filter(|track| track.stream < stream).count();
        return Ok(Pick::Feed {
            index,
            ordinal: i32::try_from(before).unwrap_or(i32::MAX),
        });
    }
    Ok(without_feeding(heard, index, &mounted, reopens))
}

/// The same pick once FFmpegInteropX has said that it can't feed the track.
pub fn unfed(heard: Heard<'_>, index: usize, reopens: bool) -> Result<Pick, Failure> {
    let mounted = heard.mounted()?;
    if index >= mounted.len() {
        return Err(UNKNOWN_TRACK);
    }
    Ok(without_feeding(heard, index, &mounted, reopens))
}

fn without_feeding(
    heard: Heard<'_>,
    index: usize,
    mounted: &[MountedTrack],
    reopens: bool,
) -> Pick {
    match heard.switches(index, mounted) {
        Pick::Reopen { .. } if !reopens => Pick::Select { index },
        pick => pick,
    }
}
