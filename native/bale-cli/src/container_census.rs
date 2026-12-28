//! Developer statistic: groups the container names that the server reports for a title's best file into those that decide
//! which demuxers matter. Counts only: it never keeps which title it was.

use std::collections::BTreeMap;
use std::io::Write;

use bale_core::dotnet::is_blank;

use crate::failure::Done;

/// ffprobe's names of a container, or a file's ending.
const KNOWN: [(&str, &[&str]); 4] = [
    ("MKV/WebM", &["matroska", "webm", "mkv", "mka", "mk3d"]),
    (
        "MP4/M4V/MOV",
        &["mov", "mp4", "m4v", "m4a", "3gp", "3g2", "mj2", "ismv"],
    ),
    (
        "TS/M2TS/MTS",
        &["mpegts", "mpegtsraw", "ts", "m2ts", "mts", "m2t", "tp"],
    ),
    ("AVI", &["avi"]),
];
const UNKNOWN: &str = "(no container info)";

/// The group of a container: ffprobe names several for one, "mov,mp4,m4a,3gp,3g2,mj2".
fn group(container: Option<&str>) -> String {
    let Some(container) = container.filter(|name| !is_blank(Some(name))) else {
        return UNKNOWN.to_owned();
    };
    let names = container.to_lowercase();
    let names = names.split(',').map(str::trim);
    let names: Vec<&str> = names.filter(|name| !name.is_empty()).collect();
    let is_one_of = |known: &[&str]| {
        let mut names = names.iter();
        names.any(|name| known.contains(&name.trim_start_matches('.')))
    };
    let known = KNOWN.iter().find(|(_, known)| is_one_of(known));
    known.map_or_else(
        || format!("other: {}", names.join(",")),
        |(name, _)| (*name).to_owned(),
    )
}

/// The four known ones first, then the others by their names, and those that nobody knows last.
fn place(group: &str) -> usize {
    let known = KNOWN.iter().position(|(name, _)| *name == group);
    known.unwrap_or(KNOWN.len() + usize::from(group == UNKNOWN))
}

/// What the server says of a title's best file.
#[derive(Default, serde::Deserialize)]
pub struct BestFile {
    container: Option<String>,
    video_codec: Option<String>,
    /// Its default track.
    audio: Option<String>,
}

#[derive(Default)]
pub struct Census {
    /// How many there are of each type of title, by their container.
    containers: BTreeMap<String, BTreeMap<&'static str, usize>>,
    /// Likewise by container and format: "MKV/WebM", "video hevc".
    formats: BTreeMap<(String, String), usize>,
}

impl Census {
    pub fn add(&mut self, kind: &'static str, file: &BestFile) {
        let group = group(file.container.as_deref());
        let of_kinds = self.containers.entry(group.clone()).or_default();
        *of_kinds.entry(kind).or_default() += 1;
        let or_unknown = |name: &Option<String>| name.clone().unwrap_or("?".to_owned());
        let (video, audio) = (or_unknown(&file.video_codec), or_unknown(&file.audio));
        for format in [format!("video {video}"), format!("audio {audio}")] {
            *self.formats.entry((group.clone(), format)).or_default() += 1;
        }
    }

    pub fn write(&self, kinds: &[&'static str], out: &mut impl Write) -> Done {
        let columns: String = kinds.iter().map(|kind| format!("{kind:>10}")).collect();
        writeln!(out, "{:<28}{columns}{:>10}", "container", "total")?;
        let mut groups: Vec<_> = self.containers.iter().collect();
        groups.sort_by_key(|(group, _)| (place(group), *group));
        for (group, of_kinds) in groups {
            let count = |kind| of_kinds.get(kind).copied().unwrap_or(0);
            let counts: String = kinds
                .iter()
                .map(|kind| format!("{:>10}", count(kind)))
                .collect();
            let total: usize = of_kinds.values().sum();
            writeln!(out, "{group:<28}{counts}{total:>10}")?;
        }
        let mut formats: Vec<_> = self.formats.iter().collect();
        formats.sort_by_key(|((group, format), count)| {
            (place(group), group, std::cmp::Reverse(**count), format)
        });
        for ((group, format), count) in formats {
            writeln!(out, "{:<44}{count:>8}", format!("{group}, {format}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_container_has_a_group() {
        for (container, expected) in [
            ("MATROSKA,WEBM", "MKV/WebM"),
            (" .mkv ", "MKV/WebM"),
            ("mkv", "MKV/WebM"),
            ("mov,mp4,m4a,3gp,3g2,mj2", "MP4/M4V/MOV"),
            (".m4v", "MP4/M4V/MOV"),
            ("MPEGTS", "TS/M2TS/MTS"),
            ("m2ts", "TS/M2TS/MTS"),
            ("avi", "AVI"),
            ("ogg, ,asf", "other: ogg,asf"),
            ("MPEG", "other: mpeg"),
            ("  ", UNKNOWN),
        ] {
            assert_eq!(group(Some(container)), expected, "{container}");
        }
        assert_eq!(group(None), UNKNOWN);
    }

    #[test]
    fn the_table_counts_by_type() {
        let file = |container: &str, video: &str| BestFile {
            container: Some(container.to_owned()),
            video_codec: Some(video.to_owned()),
            audio: None,
        };
        let mut census = Census::default();
        census.add("movie", &BestFile::default());
        census.add("movie", &file("ogg", "theora"));
        census.add("movie", &file("mkv", "hevc"));
        census.add("episode", &file("mkv", "h264"));
        census.add("episode", &file("webm", "h264"));
        let mut out = Vec::new();
        census.write(&["movie", "episode"], &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
        let lines: Vec<String> = text.lines().map(words).collect();
        assert_eq!(
            lines,
            [
                "container movie episode total",
                "MKV/WebM 1 2 3",
                "other: ogg 1 0 1",
                "(no container info) 1 0 1",
                "MKV/WebM, audio ? 3",
                "MKV/WebM, video h264 2",
                "MKV/WebM, video hevc 1",
                "other: ogg, audio ? 1",
                "other: ogg, video theora 1",
                "(no container info), audio ? 1",
                "(no container info), video ? 1",
            ]
        );
    }
}
