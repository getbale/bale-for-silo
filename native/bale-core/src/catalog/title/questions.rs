//! What the player and its start ask a title: the file they play, and the rules that need the title's files. The rules
//! are their own modules'; only the files come from here.

use serde::{Deserialize, Serialize};

use super::Title;
use crate::catalog::answer;
use crate::formatting::options::{MenuChoice, SelectorKind, SelectorOption, track_options};
use crate::formatting::{DisplayMatch, VersionChoice};
use crate::models::{DeviceCapabilities, FileVersion, Marker, PlaybackPlan};
use crate::playback_stats::plan_facts::plan_facts;
use crate::skip_markers::{MarkerRange, MarkerTimeline};
use crate::title_choice::{Launch, Pick, TitleChoice, Viewer};
use crate::track_preferences::{
    PlayedTitle, PlayerTrackPick, player_owner_id, player_settle, player_write_for,
};
use crate::{audio_selection, av1_decoder, engine_output, route, tone_map, version_notice};

impl Title {
    /// Answers the question `name`; `None` for one that a title doesn't know.
    pub fn answer(&self, name: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
        Some(match name {
            "detail" => answer(name, input, |(): ()| self),
            "file" => answer(name, input, |id: Option<String>| {
                self.version(id.as_deref()).map(PlayedFile::of)
            }),
            "tracks" => answer(name, input, |a: TracksArgs| {
                let tracks = (a.audio, a.subtitle);
                self.track_rows(a.kind, a.file.as_deref(), tracks, a.display_match.as_ref())
            }),
            "launch" => answer(name, input, |a: LaunchArgs| self.launch(a.viewer, a.file)),
            "start" => answer(name, input, |a: StartArgs| self.start(&a)),
            "files" => answer(name, input, |(): ()| self.listing()),
            // Test hook: whether a console's decode claims admit one of its files.
            #[cfg(feature = "debug-probes")]
            "decodes" => answer(name, input, |a: DecodesArgs| {
                let file = self.version(a.file.as_deref());
                file.is_some_and(|file| crate::formatting::decodes(file, &a.claims))
            }),
            _ => return self.answer_with_plan(name, input),
        })
    }

    /// The rules that take the plan that plays, by the names they have as plain calls.
    fn answer_with_plan(&self, name: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
        let files = || self.versions();
        Some(match name {
            "route.decide" => answer(name, input, |a| route::decide(a, files())),
            "tone_map.requires_tone_map" => answer(name, input, |a: ToneMapArgs| {
                tone_map::requires_tone_map(&a.plan, a.sdr_output, files(), a.hls_through_ffmpeg)
            }),
            "engine_output.decide" => answer(name, input, |a| engine_output::decide(&a, files())),
            "av1_decoder.route" => answer(name, input, |a| av1_decoder::route(&a, files())),
            "av1_decoder.prewarm_prepare" => {
                answer(name, input, |a| av1_decoder::prewarm_prepare(&a, files()))
            }
            "av1_decoder.prewarm_candidate" => {
                answer(name, input, |a| av1_decoder::prewarm_candidate(&a, files()))
            }
            "playback_stats.plan_facts" => answer(name, input, |a| plan_facts(&a, files())),
            "version_notice.describe" => {
                answer(name, input, |a| version_notice::describe_args(&a, files()))
            }
            "audio_selection.resolve_index" => {
                answer(name, input, |a: MountedAudioArgs| self.mounted_audio(&a))
            }
            "tracks.player_settle" => answer(name, input, |a: SettleArgs| {
                let file_id = a.requested_file_id.as_deref();
                let owner = self.player_owner_id();
                let (audio, subtitle) = (a.audio.as_ref(), a.subtitle.as_ref());
                player_settle(audio, subtitle, self.played(&owner), &a.plan, file_id)
            }),
            "tracks.player_write_for" => answer(name, input, |a: WriteArgs| {
                let file_id = a.requested_file_id.as_deref();
                let owner = self.player_owner_id();
                player_write_for(self.played(&owner), &a.plan, &a.pick, file_id)
            }),
            _ => return None,
        })
    }

    /// Where the skippable parts of one of its files run: the catalog names one of each kind at most.
    pub fn markers(&self, file_id: Option<&str>) -> MarkerTimeline {
        let Some(file) = self.version(file_id) else {
            return MarkerTimeline::empty();
        };
        let range = |marker: &Option<Marker>| {
            let marker = marker.as_ref()?;
            Some(MarkerRange::new(marker.start?, marker.end?))
        };
        MarkerTimeline::resolve(
            None,
            range(&file.intro),
            range(&file.credits),
            range(&file.recap),
            range(&file.preview),
        )
    }

    /// The file its page shows and Play starts, with these picks.
    pub fn version_choice<'a>(
        &'a self,
        file_id: Option<&'a str>,
        edition_id: Option<&'a str>,
        display_match: Option<&'a DisplayMatch>,
    ) -> VersionChoice<'a> {
        VersionChoice {
            versions: self.versions(),
            variants: self.variants(),
            display_match,
            file_id,
            edition_id,
            last_file_id: self.last_file_id.as_deref(),
            last_edition_key: self.last_edition_key.as_deref(),
            in_progress: self
                .playback_position_seconds
                .is_some_and(|position| position > 0.0),
            preferred_quality: None,
        }
    }

    /// The running player's menus: the rows of the file it plays, with these tracks selected. A file the title lacks shows
    /// the rows of the one Auto takes.
    pub fn track_rows(
        &self,
        kind: SelectorKind,
        file: Option<&str>,
        (audio_index, subtitle_index): (Option<i32>, Option<i32>),
        display_match: Option<&DisplayMatch>,
    ) -> Vec<SelectorOption> {
        let choice = MenuChoice {
            version: self.version_choice(file, None, display_match),
            audio_index,
            subtitle_index,
            preferred_subtitle_language: self.effective_subtitle_language.as_deref(),
        };
        track_options(kind, &choice)
    }

    /// How a start goes that no title page chose: a card's, the next episode's, or that of an extra, which names its file.
    pub fn launch(&self, viewer: Viewer, file: Option<String>) -> Launch {
        let mut choice = TitleChoice::default();
        choice.set_viewer(viewer);
        // One that isn't there leaves it to Auto.
        choice.pick(self, &Pick::Version { file });
        choice.of(self).launch()
    }

    fn start(&self, args: &StartArgs) -> StartFile<'_> {
        let refused = |refusal| StartFile {
            file_id: None,
            manages_dynamic_range: false,
            refused: Some(refusal),
        };
        let picked = args.file.as_deref();
        if picked.is_some() && self.version(picked).is_none() {
            return refused(StartRefusal::PickedFileGone);
        }
        let edition = args.edition.as_deref();
        let choice = self.version_choice(picked, edition, args.display_match.as_ref());
        let Some(index) = crate::formatting::select_version(&choice) else {
            return refused(StartRefusal::NothingPlayable);
        };
        let file = &self.versions()[index];
        StartFile {
            file_id: file.file_id.as_deref(),
            manages_dynamic_range: tone_map::can_manage(file, &args.device),
            refused: None,
        }
    }

    fn mounted_audio(&self, args: &MountedAudioArgs) -> audio_selection::Outcome {
        let file = self.version(args.file.as_deref());
        let tracks = file.and_then(|file| file.audio_tracks.as_deref());
        audio_selection::resolve_index(args.plan_index, tracks, &args.mounted, args.ffmpeg).into()
    }

    fn player_owner_id(&self) -> Option<String> {
        player_owner_id(
            Some(&self.kind),
            self.series_id.as_deref(),
            &self.content_id,
        )
    }

    fn played<'a>(&'a self, owner_id: &'a Option<String>) -> PlayedTitle<'a> {
        PlayedTitle {
            owner_id: owner_id.as_deref(),
            versions: self.versions(),
        }
    }
}

/// What the running player reads of the file it plays.
#[derive(Serialize)]
struct PlayedFile<'a> {
    chapters: Vec<PlayedChapter<'a>>,
    audio_tracks: Vec<PlayedAudioTrack<'a>>,
    video_track_count: usize,
}

#[derive(Serialize)]
struct PlayedChapter<'a> {
    start_seconds: Option<f64>,
    title: Option<&'a str>,
    thumbnail_url: Option<&'a str>,
}

#[derive(Serialize)]
struct PlayedAudioTrack<'a> {
    language: Option<&'a str>,
    codec: Option<&'a str>,
    channels: Option<i64>,
}

impl<'a> PlayedFile<'a> {
    fn of(file: &'a FileVersion) -> Self {
        let chapters = file.chapters.iter().flatten().map(|chapter| PlayedChapter {
            start_seconds: chapter.start_seconds,
            title: chapter.title.as_deref(),
            thumbnail_url: chapter.thumbnail_url.as_deref(),
        });
        let audio_tracks = file.audio_tracks.iter().flatten();
        let audio_tracks = audio_tracks.map(|track| PlayedAudioTrack {
            language: track.language.as_deref(),
            codec: track.codec.as_deref(),
            channels: track.channels,
        });
        Self {
            chapters: chapters.collect(),
            audio_tracks: audio_tracks.collect(),
            video_track_count: file.video_tracks.as_ref().map_or(0, Vec::len),
        }
    }
}

/// The running player's menus: the rows of the file it plays, with the tracks its plan selects.
#[derive(Deserialize)]
struct TracksArgs {
    kind: SelectorKind,
    file: Option<String>,
    audio: Option<i32>,
    subtitle: Option<i32>,
    /// A file the title lacks shows the rows of the one Auto takes.
    #[serde(rename = "match")]
    display_match: Option<DisplayMatch>,
}

#[derive(Deserialize)]
struct LaunchArgs {
    viewer: Viewer,
    file: Option<String>,
}

/// The page's picks of a file and an edition, for a start on this console.
#[derive(Deserialize)]
struct StartArgs {
    file: Option<String>,
    edition: Option<String>,
    #[serde(rename = "match")]
    display_match: Option<DisplayMatch>,
    device: DeviceCapabilities,
}

#[derive(Serialize)]
struct StartFile<'a> {
    file_id: Option<&'a str>,
    /// The client tone-maps this file for the display (`tone_map::can_manage`).
    manages_dynamic_range: bool,
    refused: Option<StartRefusal>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum StartRefusal {
    PickedFileGone,
    NothingPlayable,
}

#[cfg(feature = "debug-probes")]
#[derive(Deserialize)]
struct DecodesArgs {
    file: Option<String>,
    claims: Vec<crate::models::DecodeClaim>,
}

#[derive(Deserialize)]
struct ToneMapArgs {
    plan: PlaybackPlan,
    sdr_output: bool,
    hls_through_ffmpeg: bool,
}

#[derive(Deserialize)]
struct MountedAudioArgs {
    plan_index: Option<i64>,
    file: Option<String>,
    mounted: Vec<audio_selection::MountedTrack>,
    ffmpeg: bool,
}

#[derive(Deserialize)]
struct SettleArgs {
    audio: Option<PlayerTrackPick>,
    subtitle: Option<PlayerTrackPick>,
    plan: PlaybackPlan,
    requested_file_id: Option<String>,
}

#[derive(Deserialize)]
struct WriteArgs {
    pick: PlayerTrackPick,
    plan: PlaybackPlan,
    requested_file_id: Option<String>,
}

#[cfg(test)]
mod tests;
