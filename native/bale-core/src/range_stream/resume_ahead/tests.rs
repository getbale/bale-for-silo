use super::*;
use std::cell::{Cell, RefCell};

const BLOCK: u64 = 1024 * 1024;

/// A film in memory. Like the stream it only has the first block and what was asked for, from there to its block's end.
struct InMemory {
    bytes: Vec<u8>,
    goes_forward: Cell<bool>,
    wants: RefCell<Vec<(u64, u64)>>,
    place: Cell<Option<(u64, u64)>>,
    reads_on: Cell<bool>,
}

impl InMemory {
    fn new(bytes: Vec<u8>) -> InMemory {
        InMemory {
            bytes,
            goes_forward: Cell::default(),
            wants: RefCell::default(),
            place: Cell::default(),
            reads_on: Cell::default(),
        }
    }

    fn open(&self, seconds: f64) {
        run(self, BLOCK, Duration::from_secs_f64(seconds));
    }

    fn wanted(&self, position: u64) -> bool {
        let holds = |(from, to): &(u64, u64)| (*from..*to).contains(&position);
        self.wants.borrow().iter().any(holds)
    }

    fn is_on_its_way(&self, position: u64) -> bool {
        let holds =
            |(from, to): &(u64, u64)| (*from..to.next_multiple_of(BLOCK)).contains(&position);
        position < BLOCK || self.wants.borrow().iter().any(holds)
    }
}

impl Film for InMemory {
    fn length(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn read(&self, position: u64, buffer: &mut [u8]) -> usize {
        let wanted = (position + buffer.len() as u64).min(self.length());
        let mut end = position;
        while end < wanted && self.is_on_its_way(end) {
            end = ((end / BLOCK + 1) * BLOCK).min(wanted);
        }
        let (from, count) = (position as usize, (end - position) as usize);
        buffer[..count].copy_from_slice(&self.bytes[from..from + count]);
        count
    }

    fn goes_forward(&self) {
        self.goes_forward.set(true);
    }

    fn want(&self, from: u64, to: u64) {
        assert!(from < to);
        self.wants.borrow_mut().push((from, to));
    }

    fn want_place(&self, from: u64, to: u64) {
        assert!(from < to);
        self.place.set(Some((from, to)));
    }

    fn read_on(&self) {
        self.reads_on.set(true);
    }
}

fn id_bytes(id: u32) -> Vec<u8> {
    id.to_be_bytes()
        .into_iter()
        .skip_while(|byte| *byte == 0)
        .collect()
}

/// An element with a size of eight bytes, so that its length doesn't depend on its numbers.
fn element(id: u32, data: &[u8]) -> Vec<u8> {
    let mut bytes = id_bytes(id);
    bytes.extend((1u64 << 56 | data.len() as u64).to_be_bytes());
    bytes.extend(data);
    bytes
}

fn number(id: u32, value: u64) -> Vec<u8> {
    element(id, &value.to_be_bytes())
}

fn seek(target: u32, position: u64) -> Vec<u8> {
    let fields = [
        element(id::SEEK_ID, &id_bytes(target)),
        number(id::SEEK_POSITION, position),
    ];
    element(id::SEEK, &fields.concat())
}

fn track(number_: u64, kind: u64) -> Vec<u8> {
    let fields = [
        number(id::TRACK_NUMBER, number_),
        number(id::TRACK_TYPE, kind),
        element(0x86, b"V_SOMETHING"),
    ];
    element(id::TRACK_ENTRY, &fields.concat())
}

fn cue(time: u64, tracks: &[(u64, u64)]) -> Vec<u8> {
    let mut fields = number(id::CUE_TIME, time);
    for (track, cluster) in tracks {
        let position = [
            number(id::CUE_TRACK, *track),
            number(id::CUE_CLUSTER_POSITION, *cluster),
        ];
        fields.extend(element(id::CUE_TRACK_POSITIONS, &position.concat()));
    }
    element(id::CUE_POINT, &fields)
}

/// How a test film is put together.
#[derive(Clone, Copy)]
pub(in crate::range_stream) struct Layout {
    /// Seconds between two clusters, and each one's size.
    pub cluster_seconds: u64,
    pub cluster_size: usize,
    pub clusters: u64,
    /// Chapters and the index follow the clusters.
    pub index: bool,
    pub chapters: usize,
}

/// Twelve blocks: 30 KB a second.
pub(in crate::range_stream) const LONG: Layout = Layout {
    cluster_seconds: 10,
    cluster_size: 300_000,
    clusters: 40,
    index: true,
    chapters: 5000,
};

/// A film and where its parts are.
pub(in crate::range_stream) struct Made {
    pub bytes: Vec<u8>,
    pub clusters: Vec<u64>,
    pub chapters: u64,
    pub index: u64,
}

/// Audio is track 1 and video track 2.
pub(in crate::range_stream) fn make(layout: &Layout) -> Made {
    let ticks = (layout.clusters * layout.cluster_seconds * 1000) as f64;
    let info = [
        number(id::TIMESTAMP_SCALE, 1_000_000),
        element(id::DURATION, &ticks.to_be_bytes()),
    ];
    let info = element(id::INFO, &info.concat());
    let tracks = element(id::TRACKS, &[track(1, 2), track(2, 1)].concat());
    let head = |chapters: u64, index: u64| {
        let mut seeks = vec![seek(id::INFO, 0), seek(id::TRACKS, 0)];
        // Not in the order of the film.
        if layout.index {
            seeks.push(seek(id::CUES, index));
        }
        if layout.chapters > 0 {
            seeks.push(seek(id::CHAPTERS, chapters));
        }
        element(id::SEEK_HEAD, &seeks.concat())
    };
    let mut bytes = element(id::EBML, &number(0x4286, 1));
    // The Segment's size is unknown, as in a file written in one go.
    bytes.extend(id_bytes(id::SEGMENT));
    bytes.extend([0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    let segment = bytes.len() as u64;
    let first = (head(0, 0).len() + info.len() + tracks.len()) as u64;
    let cluster = element(id::CLUSTER, &vec![0; layout.cluster_size]);
    let at = |number: u64| first + number * cluster.len() as u64;
    let chapters = match layout.chapters {
        0 => Vec::new(),
        size => element(id::CHAPTERS, &vec![0; size]),
    };
    let index = at(layout.clusters) + chapters.len() as u64;
    bytes.extend(head(at(layout.clusters), index));
    bytes.extend(info);
    bytes.extend(tracks);
    for _ in 0..layout.clusters {
        bytes.extend(&cluster);
    }
    bytes.extend(chapters);
    if layout.index {
        let cues = (0..layout.clusters).flat_map(|number| {
            let time = number * layout.cluster_seconds * 1000;
            // The audio's cue names a cluster of its own, which isn't the video's.
            cue(time, &[(1, at(0)), (2, at(number))])
        });
        bytes.extend(element(id::CUES, &cues.collect::<Vec<_>>()));
    }
    Made {
        bytes,
        clusters: (0..layout.clusters)
            .map(|number| segment + at(number))
            .collect(),
        chapters: segment + at(layout.clusters),
        index: segment + index,
    }
}

#[test]
fn a_resumed_film_gets_its_chapters_index_and_place() {
    let made = make(&LONG);
    let film = InMemory::new(made.bytes);
    film.open(125.0);
    assert!(film.goes_forward.get());
    // Of what follows the clusters the first one comes first: a fetch brings what follows its start, not what lies before.
    let wants = film.wants.borrow();
    let behind: Vec<_> = wants
        .iter()
        .map(|want| want.0)
        .filter(|from| *from > made.clusters[0])
        .collect();
    assert_eq!(behind[..2], [made.chapters, made.index]);
    drop(wants);
    assert!(film.wanted(film.length() - 1), "all of the index");
    // The keyframe before the place, and a second of film after it.
    let (from, to) = film.place.get().unwrap();
    assert_eq!(from, made.clusters[12]);
    assert_eq!(to - from, READ);
    assert!(!film.reads_on.get());
}

#[test]
fn the_place_is_the_last_keyframe_at_or_before_it() {
    let made = make(&LONG);
    let film = InMemory::new(made.bytes);
    for (seconds, cluster) in [(0.5, 0), (9.999, 0), (10.0, 1), (399.0, 39), (9999.0, 39)] {
        film.open(seconds);
        let (from, _) = film.place.get().unwrap();
        assert_eq!(from, made.clusters[cluster], "{seconds}");
    }
}

#[test]
fn a_film_from_its_start_gets_what_follows_the_clusters_and_reads_on() {
    // The index lies further behind the chapters' start than is read of them.
    let made = make(&Layout {
        chapters: 100_000,
        ..LONG
    });
    let film = InMemory::new(made.bytes);
    film.open(0.0);
    assert!(film.wanted(made.chapters));
    assert!(!film.wanted(made.index));
    assert!(film.reads_on.get());
    assert_eq!(film.place.get(), None);
}

#[test]
fn a_resumed_film_with_much_to_show_reads_on_too() {
    // 1.5 MB a second: its first second is longer than the first block.
    let made = make(&Layout {
        cluster_seconds: 1,
        cluster_size: 1_500_000,
        clusters: 6,
        ..LONG
    });
    let film = InMemory::new(made.bytes);
    film.open(3.2);
    assert!(film.reads_on.get());
    let (from, to) = film.place.get().unwrap();
    assert_eq!(from, made.clusters[3]);
    assert!((1_500_000..1_600_000).contains(&(to - from)));
}

#[test]
fn an_index_across_two_blocks_is_read_to_its_end() {
    // 10,000 cues of some 110 bytes, wherever the blocks' borders fall.
    let made = make(&Layout {
        cluster_seconds: 1,
        cluster_size: 300,
        clusters: 10_000,
        index: true,
        chapters: 0,
    });
    let film = InMemory::new(made.bytes);
    assert!(film.length() / BLOCK > made.index / BLOCK);
    film.open(9_999.0);
    let (from, _) = film.place.get().unwrap();
    assert_eq!(from, made.clusters[9_999]);
}

#[test]
fn without_an_index_only_the_rest_of_the_head_comes_early() {
    let made = make(&Layout {
        index: false,
        ..LONG
    });
    let film = InMemory::new(made.bytes);
    film.open(125.0);
    assert!(film.wanted(made.chapters));
    assert_eq!(film.place.get(), None);
    assert!(film.reads_on.get());
}

#[test]
fn anything_else_is_left_to_its_demuxer() {
    let mp4 = [
        &[0, 0, 0, 24][..],
        b"ftypisom\0\0\x02\0isomiso2avc1mp41",
        &[0; 5000],
    ]
    .concat();
    for bytes in [mp4, vec![0; 5000], vec![0x47; 5000], b"\x1A\x45".to_vec()] {
        let film = InMemory::new(bytes);
        film.open(100.0);
        assert!(film.wants.borrow().is_empty() && film.place.get().is_none());
        assert!(film.reads_on.get() && !film.goes_forward.get());
    }
}

/// Damage may only make it stop early or ask for the wrong blocks: no panic and no endless walk.
#[test]
fn a_damaged_film_only_ends_it() {
    let whole = make(&Layout {
        cluster_size: 100,
        clusters: 5,
        chapters: 50,
        ..LONG
    });
    for position in 0..whole.bytes.len() {
        for flip in [0x01, 0x80, 0xFF] {
            let mut bytes = whole.bytes.clone();
            bytes[position] ^= flip;
            let film = InMemory::new(bytes);
            film.open(25.0);
            assert!(film.reads_on.get() || film.place.get().is_some());
        }
        let film = InMemory::new(whole.bytes[..position].to_vec());
        film.open(25.0);
        assert!(film.reads_on.get() || film.place.get().is_some());
    }
}
