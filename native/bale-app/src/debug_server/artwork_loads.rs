//! `artwork-loads`: what the pictures of the last pages came from, and how long they took. A load goes from one page's coming on
//! screen to the next one's.

use std::collections::VecDeque;

use serde::Deserialize;

/// So many pages count.
const KEEPS: usize = 8;

/// What the store of pictures has counted so far (native/bale-core/src/pictures.rs's `Stats`), as JSON.
#[derive(Clone, Debug, Default, Deserialize)]
struct Counted {
    now_ms: i64,
    found: i64,
    not_found: i64,
    joined: i64,
    downloads: Vec<Download>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Download {
    start_ms: i64,
    end_ms: i64,
    ok: bool,
    bytes: i64,
}

impl Counted {
    fn read(stats: Option<&str>) -> Option<Self> {
        serde_json::from_str(stats?).ok()
    }
}

#[derive(Debug)]
struct Load {
    page: String,
    number: u32,
    /// Without its downloads.
    start: Counted,
}

#[derive(Debug, Default)]
pub struct ArtworkLoads {
    loads: VecDeque<Load>,
    last: u32,
}

impl ArtworkLoads {
    /// `stats`: none before there is a store.
    pub fn begin(&mut self, page: String, stats: Option<&str>) {
        self.last += 1;
        let start = Counted {
            downloads: Vec::new(),
            ..Counted::read(stats).unwrap_or_default()
        };
        self.loads.push_back(Load {
            page,
            number: self.last,
            start,
        });
        if self.loads.len() > KEEPS {
            self.loads.pop_front();
        }
    }

    /// The pages so far count no more; the caller has cleared the store.
    pub fn clear(&mut self) -> &'static str {
        self.loads.clear();
        "artwork-loads: cache cleared\n"
    }

    pub fn describe(&self, stats: Option<&str>) -> String {
        let Some(now) = Counted::read(stats).filter(|_| !self.loads.is_empty()) else {
            return "artwork-loads: no page loads\n".to_owned();
        };
        let next = self.loads.iter().skip(1).map(|load| Some(&load.start));
        let ends = next.chain([None]);
        self.loads
            .iter()
            .zip(ends)
            .map(|(load, end)| load.describe(end, &now))
            .collect()
    }
}

impl Load {
    /// `end`: what was counted as the next page came. None: this is the last.
    fn describe(&self, end: Option<&Counted>, now: &Counted) -> String {
        let is_its = |download: &&Download| {
            download.start_ms >= self.start.now_ms
                && end.is_none_or(|end| download.start_ms < end.now_ms)
        };
        let downloads: Vec<_> = now.downloads.iter().filter(is_its).collect();
        let mut times: Vec<_> = downloads.iter().map(|d| d.end_ms - d.start_ms).collect();
        times.sort_unstable();
        let first = downloads.iter().map(|d| d.start_ms).min().unwrap_or(0);
        let last = downloads.iter().map(|d| d.end_ms).max().unwrap_or(0);
        let bytes: i64 = downloads.iter().map(|d| d.bytes).sum();
        let end = end.unwrap_or(now);
        format!(
            "load={} page={} found={} not-found={} joined={} downloads={} failed={} KB={:.1} elapsed-ms={} median-ms={:.1}\n",
            self.number,
            self.page,
            end.found - self.start.found,
            end.not_found - self.start.not_found,
            end.joined - self.start.joined,
            downloads.len(),
            downloads.iter().filter(|d| !d.ok).count(),
            bytes as f64 / 1024.0,
            last - first,
            median(&times),
        )
    }
}

fn median(sorted: &[i64]) -> f64 {
    let Some(last) = sorted.len().checked_sub(1) else {
        return 0.0;
    };
    (sorted[sorted.len() / 2] + sorted[last / 2]) as f64 / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(now_ms: i64, found: i64, downloads: &[(i64, i64, bool, i64)]) -> String {
        let downloads: Vec<_> = downloads
            .iter()
            .map(|(start, end, ok, bytes)| {
                serde_json::json!({"start_ms": start, "end_ms": end, "ok": ok, "bytes": bytes,
                    "attempts": 1, "status": 200})
            })
            .collect();
        serde_json::json!({"now_ms": now_ms, "found": found, "not_found": 1, "joined": 2, "downloads": downloads})
            .to_string()
    }

    #[test]
    fn nothing_was_loaded_before_there_is_a_page_or_a_store() {
        let mut loads = ArtworkLoads::default();
        let none = "artwork-loads: no page loads\n";
        assert_eq!(loads.describe(Some(&stats(5, 0, &[]))), none);
        loads.begin("Home/New".into(), None);
        assert_eq!(loads.describe(None), none);
        // What the store counts from its beginning on is that page's.
        assert!(
            loads
                .describe(Some(&stats(5, 3, &[])))
                .contains(" found=3 ")
        );
        assert_eq!(loads.clear(), "artwork-loads: cache cleared\n");
        assert_eq!(loads.describe(Some(&stats(5, 0, &[]))), none);
    }

    #[test]
    fn each_page_has_what_began_while_it_was_on_screen() {
        let mut loads = ArtworkLoads::default();
        loads.begin("Home/New".into(), Some(&stats(100, 5, &[])));
        loads.begin("RustAppPage/New".into(), Some(&stats(1000, 9, &[])));
        let downloads = [
            (99, 120, true, 9),
            (100, 160, true, 1024),
            (300, 1100, false, 0),
            (400, 440, true, 512),
            (500, 600, true, 0),
            (1000, 1030, true, 2048),
        ];
        assert_eq!(
            loads.describe(Some(&stats(2000, 12, &downloads))),
            "load=1 page=Home/New found=4 not-found=0 joined=0 downloads=4 failed=1 KB=1.5 elapsed-ms=1000 median-ms=80.0\n\
             load=2 page=RustAppPage/New found=3 not-found=0 joined=0 downloads=1 failed=0 KB=2.0 elapsed-ms=30 median-ms=30.0\n"
        );
    }

    #[test]
    fn the_last_pages_count() {
        let mut loads = ArtworkLoads::default();
        for _ in 0..KEEPS + 2 {
            loads.begin("Home/Back".into(), None);
        }
        let text = loads.describe(Some(&stats(1, 0, &[])));
        assert_eq!(text.lines().count(), KEEPS);
        assert!(text.starts_with("load=3 ") && text.contains("\nload=10 "));
    }
}
