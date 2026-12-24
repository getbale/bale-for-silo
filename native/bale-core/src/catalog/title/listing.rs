//! A title's files as `bale-cli detail` prints them: a line per file and one per track of it.

use super::Title;
use crate::formatting::options::{MenuChoice, SelectorKind, track_options};
use crate::formatting::version_labels::{compact_label, detail_label, join_tokens};
use crate::models::FileVersion;

impl Title {
    pub(super) fn listing(&self) -> Vec<String> {
        let files = self.versions().iter();
        files.flat_map(|file| self.listed(file)).collect()
    }

    fn listed(&self, file: &FileVersion) -> Vec<String> {
        let id = file.file_id.as_deref();
        let label = join_tokens([compact_label(file), detail_label(file)].map(Some));
        let mut lines = vec![format!("  version file={} {label}", text(&file.file_id))];
        lines.extend(file.video_tracks.iter().flatten().map(|track| {
            let (width, height) = (text(&track.width), text(&track.height));
            let (codec, bits) = (text(&track.codec), text(&track.bit_depth));
            let (transfer, rate) = (text(&track.color_transfer), text(&track.frame_rate));
            format!(
                "    video codec={codec} {width}x{height} bits={bits} transfer={transfer} fps={rate}"
            )
        }));
        // Silo's alternate-version fallback only moves between files with matching keys.
        let (edition, group) = (text(&file.edition_key), text(&file.presentation_group_key));
        let kind = text(&file.presentation_kind);
        if [&edition, &group, &kind].iter().any(|key| !key.is_empty()) {
            let part = text(&file.presentation_part_index);
            lines.push(format!(
                "    edition={edition} group={group} kind={kind} part={part}"
            ));
        }
        let choice = MenuChoice {
            version: self.version_choice(id, None, None),
            ..Default::default()
        };
        let rows = track_options(SelectorKind::Audio, &choice);
        let tracks = file.audio_tracks.iter().flatten().zip(rows);
        lines.extend(tracks.enumerate().map(|(index, (track, row))| {
            let (codec, language) = (text(&track.codec), text(&track.language));
            let (layout, title) = (text(&track.layout), text(&track.title));
            let (name, detail) = (row.title, row.detail);
            format!(
                "    audio #{index} codec={codec} lang={language} layout={layout} title=\"{title}\": {name}, {detail}"
            )
        }));
        let tracks = file.subtitle_tracks.iter().flatten().enumerate();
        lines.extend(tracks.map(|(index, track)| {
            let (codec, language) = (text(&track.codec), text(&track.language));
            let (external, forced) = (flag(track.external), flag(track.forced));
            format!(
                "    subtitle #{index} codec={codec} lang={language} external={external} forced={forced}"
            )
        }));
        lines
    }
}

/// What the server leaves out is empty.
fn text(value: &Option<impl ToString>) -> String {
    value.as_ref().map(ToString::to_string).unwrap_or_default()
}

fn flag(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "True",
        Some(false) => "False",
        None => "",
    }
}
