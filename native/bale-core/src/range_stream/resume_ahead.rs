//! What opening a film needs is asked for before the demuxer gets there. The demuxer learns it only step by step: the
//! film's head, what the head says follows the clusters, and for a resumed film the index (Cues) and at last the place
//! itself. Each step is a round trip: with a server 130 ms away they were 1.4 s of a 3.1 s start. This reads the same few
//! elements as they arrive and asks for all of it as soon as it can be known.
//!
//! It only asks for blocks early. Whatever it doesn't understand ends it, and the demuxer finds its own way as before.
//! Matroska and WebM (RFC 9559); other containers end it at their first bytes.

use std::time::Duration;

mod id {
    pub const EBML: u32 = 0x1A45_DFA3;
    pub const SEGMENT: u32 = 0x1853_8067;
    pub const SEEK_HEAD: u32 = 0x114D_9B74;
    pub const SEEK: u32 = 0x4DBB;
    pub const SEEK_ID: u32 = 0x53AB;
    pub const SEEK_POSITION: u32 = 0x53AC;
    pub const INFO: u32 = 0x1549_A966;
    pub const TIMESTAMP_SCALE: u32 = 0x002A_D7B1;
    pub const DURATION: u32 = 0x4489;
    pub const TRACKS: u32 = 0x1654_AE6B;
    pub const TRACK_ENTRY: u32 = 0xAE;
    pub const TRACK_NUMBER: u32 = 0xD7;
    pub const TRACK_TYPE: u32 = 0x83;
    pub const CHAPTERS: u32 = 0x1043_A770;
    pub const ATTACHMENTS: u32 = 0x1941_A469;
    pub const CLUSTER: u32 = 0x1F43_B675;
    pub const CUES: u32 = 0x1C53_BB6B;
    pub const CUE_POINT: u32 = 0xBB;
    pub const CUE_TIME: u32 = 0xB3;
    pub const CUE_TRACK_POSITIONS: u32 = 0xB7;
    pub const CUE_TRACK: u32 = 0xF7;
    pub const CUE_CLUSTER_POSITION: u32 = 0xF1;
}

/// The film as the stream has it.
pub(super) trait Film {
    fn length(&self) -> u64;
    /// Fills `buffer` from `position` on as far as the film is on its way, waiting for the bytes; the count.
    fn read(&self, position: u64, buffer: &mut [u8]) -> usize;
    /// From wherever the player goes in the film it reads on, never a little before: a fetch may begin right there.
    fn goes_forward(&self);
    /// Fetches what holds `from..to` before anything else. The player reads it to open the film, and not on from there.
    fn want(&self, from: u64, to: u64);
    /// Fetches the place, as [`Film::want`]; the player reads on from there.
    fn want_place(&self, from: u64, to: u64);
    /// The player reads on from the first block.
    fn read_on(&self);
}

/// What the demuxer reads of an element at once.
const READ: u64 = 64 * 1024;
/// Holds most films' index. It often lies across two blocks, which then come together.
const INDEX: u64 = 256 * 1024;
/// How much of the film the player reads before it shows the first picture, at either position.
const FIRST_SECONDS: f64 = 1.0;
/// Bounds against files that only look like Matroska.
const MOST_ELEMENTS: usize = 64;
const MOST_INDEX: u64 = 16 * 1024 * 1024;

/// Asks for all that opening at `place` needs (zero: from the start); `block` is the stream's block size.
pub(super) fn run(film: &impl Film, block: u64, place: Duration) {
    if ask(film, block, place).is_none() {
        film.read_on();
    }
}

/// None when the player reads on from the head, as far as it can tell.
fn ask(film: &impl Film, block: u64, place: Duration) -> Option<()> {
    let mut elements = Elements::new(film);
    let head = Head::read(&mut elements)?;
    film.goes_forward();
    let mut wants: Vec<(u64, u64)> = Vec::new();
    for (target, position) in &head.targets {
        match *target {
            // Those the demuxer follows when it opens.
            id::INFO | id::TRACKS | id::CHAPTERS | id::ATTACHMENTS => wants.push((*position, READ)),
            id::CUES if !place.is_zero() => wants.push((*position, INDEX)),
            _ => {}
        }
    }
    // The first one in a block first: its fetch brings the others too.
    wants.sort_unstable();
    for (position, size) in wants {
        film.want(position, position.saturating_add(size));
    }
    if place.is_zero() {
        return None;
    }
    let index = head.target(id::CUES)?;
    let first_seconds = head
        .duration_ns
        .filter(|ns| *ns > 0.0)
        .map(|ns| (film.length() as f64 / ns * 1e9 * FIRST_SECONDS) as u64);
    if first_seconds.is_none_or(|bytes| head.end.saturating_add(bytes) > block) {
        film.read_on();
    }
    let cues = elements.at(index).filter(|cues| cues.id == id::CUES)?;
    let end = cues.end().filter(|end| end - cues.data <= MOST_INDEX)?;
    film.want(cues.data, end);
    let start = head.cluster_at(&mut elements, cues.data, end, place)?;
    let bytes = first_seconds.unwrap_or(0).max(READ);
    film.want_place(start, start.saturating_add(bytes));
    Some(())
}

/// An element's ID, where its data starts and its size (None = unknown).
struct Element {
    id: u32,
    data: u64,
    size: Option<u64>,
}

impl Element {
    fn end(&self) -> Option<u64> {
        self.data.checked_add(self.size?)
    }
}

/// Reads elements through a small window, so that a run of tiny ones asks the film once.
struct Elements<'a, F: Film> {
    film: &'a F,
    window: Vec<u8>,
    start: u64,
}

impl<'a, F: Film> Elements<'a, F> {
    fn new(film: &'a F) -> Self {
        Elements {
            film,
            window: Vec::new(),
            start: 0,
        }
    }

    fn bytes(&mut self, position: u64, count: usize) -> Option<&[u8]> {
        const WINDOW: u64 = 4096;
        let end = position.checked_add(count as u64)?;
        if position < self.start || end > self.start + self.window.len() as u64 {
            let left = self.film.length().checked_sub(position)?;
            self.window
                .resize(left.min(WINDOW.max(count as u64)) as usize, 0);
            let read = self.film.read(position, &mut self.window);
            self.window.truncate(read);
            self.start = position;
        }
        let from = (position - self.start) as usize;
        self.window.get(from..from + count)
    }

    /// The element whose header is at `position`.
    fn at(&mut self, position: u64) -> Option<Element> {
        // An ID of up to four bytes, then a size of up to eight.
        let left = self.film.length().checked_sub(position)?.min(12) as usize;
        let header = self.bytes(position, left)?;
        let id_length = header.first()?.leading_zeros() as usize + 1;
        let id = header.get(..id_length).filter(|_| id_length <= 4)?;
        let id = unsigned(id);
        let first = *header.get(id_length)?;
        let size_length = first.leading_zeros() as usize + 1;
        let size = header
            .get(id_length..id_length + size_length)
            .filter(|_| size_length <= 8)?;
        let value = unsigned(size) & !(1 << (7 * size_length));
        Some(Element {
            id: id as u32,
            data: position + (id_length + size_length) as u64,
            // All ones: unknown.
            size: (value != (1 << (7 * size_length)) - 1).then_some(value),
        })
    }

    /// Calls `child` with every element between `from` and `to`, until it returns None or one is broken.
    fn each(
        &mut self,
        from: u64,
        to: u64,
        mut child: impl FnMut(&mut Self, &Element) -> Option<()>,
    ) -> Option<()> {
        let mut position = from;
        while position < to {
            let element = self.at(position)?;
            position = element.end()?;
            child(self, &element)?;
        }
        Some(())
    }

    /// An unsigned integer's value.
    fn value(&mut self, element: &Element) -> Option<u64> {
        let size = element.size.filter(|size| *size <= 8)? as usize;
        Some(unsigned(self.bytes(element.data, size)?))
    }

    fn float(&mut self, element: &Element) -> Option<f64> {
        let size = element.size.filter(|size| *size <= 8)? as usize;
        let bytes = self.bytes(element.data, size)?;
        match size {
            4 => Some(f64::from(f32::from_be_bytes(bytes.try_into().ok()?))),
            8 => Some(f64::from_be_bytes(bytes.try_into().ok()?)),
            _ => None,
        }
    }
}

fn unsigned(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0, |value, byte| value << 8 | u64::from(*byte))
}

/// What the film says before its clusters.
#[derive(Default)]
struct Head {
    /// Nanoseconds per tick.
    scale: u64,
    duration_ns: Option<f64>,
    /// The first video track's number: the one the player seeks by.
    video: Option<u64>,
    /// The Segment's data, which all positions count from.
    segment: u64,
    /// Elements and where the SeekHead (or the way there) says they are.
    targets: Vec<(u32, u64)>,
    /// Where the walk through the head ended.
    end: u64,
}

impl Head {
    /// None for anything but Matroska.
    fn read(elements: &mut Elements<impl Film>) -> Option<Head> {
        let first = elements.at(0).filter(|first| first.id == id::EBML)?;
        let mut position = first.end()?;
        // Padding may stand before the Segment.
        let segment = loop {
            let element = elements.at(position)?;
            if element.id == id::SEGMENT {
                break element;
            }
            position = element.end()?;
        };
        let mut head = Head {
            scale: 1_000_000,
            segment: segment.data,
            end: segment.data,
            ..Head::default()
        };
        // Where the walk stops short, what it found by then still helps.
        let _ = head.walk(elements);
        Some(head)
    }

    /// Reads the elements before the clusters, until Info, Tracks and the index's position are known: the rest of the
    /// head (fonts, a cover) can be long.
    fn walk(&mut self, elements: &mut Elements<impl Film>) -> Option<()> {
        let (mut info, mut tracks) = (false, false);
        for _ in 0..MOST_ELEMENTS {
            if info && tracks && self.target(id::CUES).is_some() {
                break;
            }
            let element = elements.at(self.end)?;
            if element.id == id::CLUSTER {
                break;
            }
            let end = element.end()?;
            match element.id {
                id::SEEK_HEAD => self.read_targets(elements, &element, end)?,
                id::INFO => {
                    self.read_info(elements, &element, end)?;
                    info = true;
                }
                id::TRACKS => {
                    self.read_video_track(elements, &element, end)?;
                    tracks = true;
                }
                id::CUES => self.targets.push((id::CUES, self.end)),
                _ => {}
            }
            self.end = end;
        }
        Some(())
    }

    fn target(&self, id: u32) -> Option<u64> {
        let (_, position) = self.targets.iter().find(|(target, _)| *target == id)?;
        Some(*position)
    }

    fn read_targets(
        &mut self,
        elements: &mut Elements<impl Film>,
        seek_head: &Element,
        end: u64,
    ) -> Option<()> {
        elements.each(seek_head.data, end, |elements, seek| {
            if seek.id != id::SEEK || self.targets.len() >= MOST_ELEMENTS {
                return Some(());
            }
            let (mut target, mut position) = (None, None);
            elements.each(seek.data, seek.end()?, |elements, field| {
                match field.id {
                    id::SEEK_ID => target = elements.value(field),
                    id::SEEK_POSITION => position = elements.value(field),
                    _ => {}
                }
                Some(())
            })?;
            if let (Some(target), Some(position)) = (target, position) {
                let position = self.segment.checked_add(position)?;
                self.targets.push((target as u32, position));
            }
            Some(())
        })
    }

    fn read_info(
        &mut self,
        elements: &mut Elements<impl Film>,
        info: &Element,
        end: u64,
    ) -> Option<()> {
        let mut ticks = None;
        elements.each(info.data, end, |elements, field| {
            match field.id {
                id::TIMESTAMP_SCALE => self.scale = elements.value(field)?,
                id::DURATION => ticks = elements.float(field),
                _ => {}
            }
            Some(())
        })?;
        self.duration_ns = ticks.map(|ticks| ticks * self.scale as f64);
        Some(())
    }

    fn read_video_track(
        &mut self,
        elements: &mut Elements<impl Film>,
        tracks: &Element,
        end: u64,
    ) -> Option<()> {
        const VIDEO: u64 = 1;
        elements.each(tracks.data, end, |elements, track| {
            if track.id != id::TRACK_ENTRY || self.video.is_some() {
                return Some(());
            }
            let (mut number, mut kind) = (None, None);
            elements.each(track.data, track.end()?, |elements, field| {
                match field.id {
                    id::TRACK_NUMBER => number = elements.value(field),
                    id::TRACK_TYPE => kind = elements.value(field),
                    _ => {}
                }
                Some(())
            })?;
            if kind == Some(VIDEO) {
                self.video = number;
            }
            Some(())
        })
    }

    /// The cluster the index names for the last keyframe at or before `place`; the first one when there is none.
    fn cluster_at(
        &self,
        elements: &mut Elements<impl Film>,
        from: u64,
        to: u64,
        place: Duration,
    ) -> Option<u64> {
        let mut found = None;
        // A broken entry ends the walk; what it found by then is still a good guess.
        let _ = elements.each(from, to, |elements, point| {
            if point.id != id::CUE_POINT {
                return Some(());
            }
            let (mut time, mut position) = (None, None);
            elements.each(point.data, point.end()?, |elements, field| {
                match field.id {
                    id::CUE_TIME => time = elements.value(field),
                    id::CUE_TRACK_POSITIONS if position.is_none() => {
                        position = self.cue_position(elements, field)?;
                    }
                    _ => {}
                }
                Some(())
            })?;
            let (Some(time), Some(position)) = (time, position) else {
                return Some(());
            };
            let late = u128::from(time) * u128::from(self.scale) > place.as_nanos();
            if !late || found.is_none() {
                found = self.segment.checked_add(position);
            }
            (!late).then_some(())
        });
        found.filter(|cluster| *cluster < elements.film.length())
    }

    /// The cluster of one track's cue; Some(None) for a track the player doesn't seek by.
    fn cue_position(
        &self,
        elements: &mut Elements<impl Film>,
        positions: &Element,
    ) -> Option<Option<u64>> {
        let (mut track, mut cluster) = (None, None);
        elements.each(positions.data, positions.end()?, |elements, field| {
            match field.id {
                id::CUE_TRACK => track = elements.value(field),
                id::CUE_CLUSTER_POSITION => cluster = elements.value(field),
                _ => {}
            }
            Some(())
        })?;
        Some(cluster.filter(|_| self.video.is_none() || track == self.video))
    }
}

#[cfg(test)]
pub(in crate::range_stream) mod tests;
