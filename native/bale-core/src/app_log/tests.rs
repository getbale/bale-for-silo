use std::path::Path;

use super::recent::KEEPS;
use super::*;

/// 2026-12-28 08:05:09.1234567 UTC.
const MOMENT: i64 = 17_984_451_091_234_567;

fn on_time() -> Moment {
    Moment {
        ticks: MOMENT,
        offset_minutes: 60,
    }
}

const TIME: &str = "2026-12-28T09:05:09.1234567+01:00";

/// A folder that goes with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("bale-app-log-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn log(&self, build: Build) -> AppLog {
        AppLog::new(build, Some(self.0.clone()), on_time)
    }

    fn read(&self, file: &str) -> Option<String> {
        fs::read_to_string(self.0.join(file)).ok()
    }

    fn fill(&self, bytes: usize) {
        fs::write(self.0.join(FILE), vec![b'x'; bytes]).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_time_is_written_as_dotnet_does() {
    let text = |ticks, offset_minutes| {
        Moment {
            ticks,
            offset_minutes,
        }
        .text()
    };
    assert_eq!(text(MOMENT, 60), TIME);
    assert_eq!(text(MOMENT, 0), "2026-12-28T08:05:09.1234567+00:00");
    assert_eq!(text(MOMENT, -570), "2026-12-27T22:35:09.1234567-09:30");
    assert_eq!(text(0, 0), "1970-01-01T00:00:00.0000000+00:00");
    assert_eq!(text(-1, 0), "1969-12-31T23:59:59.9999999+00:00");
}

#[test]
fn a_panic_is_written_and_never_waits_for_a_line_that_cannot_end() {
    let folder = Folder::new("panic");
    let log = folder.log(Build::Release);
    log.panicked("PANIC: one");
    {
        // As when the panic came while this thread was writing.
        let _line = log.gate.lock().unwrap();
        log.panicked("PANIC: two");
    }
    let broke = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _line = log.gate.lock().unwrap();
        panic!("while a line was written");
    }));
    assert!(broke.is_err());
    log.panicked("PANIC: three");
    let text = folder.read(FILE).unwrap();
    assert_eq!(
        text,
        format!("{TIME} ERROR PANIC: one\r\n{TIME} ERROR PANIC: three\r\n")
    );
}

#[test]
fn a_line_has_its_time_and_level_and_ends_as_windows_does() {
    let folder = Folder::new("form");
    let log = folder.log(Build::Release);
    log.write(Level::Info, "one");
    log.write(Level::Error, "two: failed\nat a place");
    let expected = format!("{TIME} INFO one\r\n{TIME} ERROR two: failed\nat a place\r\n");
    assert_eq!(folder.read(FILE), Some(expected));
}

#[test]
fn each_build_has_its_own_redaction() {
    let line = "open https://media.example.com/x?st=abc&start=5";
    for (build, kept) in [
        (Build::Release, "open https://[redacted]"),
        (
            Build::Debug,
            "open https://media.example.com/x?st=[redacted]&start=5",
        ),
    ] {
        let folder = Folder::new(&format!("redaction-{build:?}"));
        let log = folder.log(build);
        log.write(Level::Error, line);
        log.write(Level::Info, line);
        log.lines(&[line, "plain"]);
        let expected = format!(
            "{TIME} ERROR {kept}\r\n{TIME} INFO {kept}\r\n{TIME} INFO {kept}\r\n{TIME} INFO plain\r\n"
        );
        assert_eq!(folder.read(FILE), Some(expected));
    }
}

#[test]
fn a_line_that_cannot_be_masked_is_withheld() {
    let folder = Folder::new("withheld");
    let log = AppLog {
        rule: |_| panic!("no rule"),
        ..folder.log(Build::Release)
    };
    log.write(Level::Error, "open https://media.example.com/x?st=abc");
    log.lines(&["one", "two"]);
    let expected =
        format!("{TIME} ERROR {WITHHELD}\r\n{TIME} INFO {WITHHELD}\r\n{TIME} INFO {WITHHELD}\r\n");
    assert_eq!(folder.read(FILE), Some(expected));
}

#[test]
fn lines_that_belong_together_stay_together() {
    let folder = Folder::new("together");
    let log = folder.log(Build::Debug);
    log.lines(&[]);
    assert_eq!(folder.read(FILE), None);
    std::thread::scope(|threads| {
        for name in ["a", "b", "c", "d"] {
            let log = &log;
            threads.spawn(move || {
                for _ in 0..50 {
                    log.lines(&[name, name, name]);
                }
            });
        }
    });
    let (lines, next) = log.since(0);
    assert_eq!((lines.len(), next), (600, 600));
    for three in lines.chunks(3) {
        assert!(three.iter().all(|line| *line == three[0]), "{three:?}");
    }
    assert_eq!(folder.read(FILE).unwrap(), lines.join("\r\n") + "\r\n");
}

#[test]
fn a_debug_build_keeps_the_newest_lines_by_number() {
    let log = AppLog::new(Build::Debug, None, on_time);
    assert_eq!(log.since(0), (Vec::new(), 0));
    for number in 1..=KEEPS + 5 {
        log.write(Level::Info, &number.to_string());
    }
    let newest = KEEPS as i64 + 5;
    let ends = |since| {
        let (lines, next) = log.since(since);
        assert_eq!(next, newest);
        let message = |line: &String| line.rsplit(' ').next().unwrap().to_owned();
        (
            lines.len(),
            lines.first().map(message),
            lines.last().map(message),
        )
    };
    let all = (KEEPS, Some("6".to_owned()), Some(newest.to_string()));
    assert_eq!(ends(0), all);
    assert_eq!(ends(-7), all);
    assert_eq!(ends(i64::MIN), all);
    let last = Some(newest.to_string());
    assert_eq!(ends(newest - 1), (1, last.clone(), last));
    assert_eq!(ends(newest), (0, None, None));
    assert_eq!(ends(i64::MAX), (0, None, None));
}

#[test]
fn a_release_build_keeps_no_lines_in_memory() {
    let log = AppLog::new(Build::Release, None, on_time);
    log.write(Level::Info, "one");
    assert_eq!(log.since(0), (Vec::new(), 0));
}

#[test]
fn a_full_file_starts_again() {
    let limit = MAX_BYTES as usize;
    let line = format!("{TIME} INFO new\r\n");

    let folder = Folder::new("full-release");
    let log = folder.log(Build::Release);
    folder.fill(limit);
    log.write(Level::Info, "new");
    // Up to the limit it goes on.
    assert_eq!(folder.read(FILE).unwrap().len(), limit + line.len());
    log.write(Level::Info, "new");
    assert_eq!(folder.read(FILE), Some(line.clone()));
    assert_eq!(folder.read(PREVIOUS_FILE), None);

    let folder = Folder::new("full-debug");
    let log = folder.log(Build::Debug);
    fs::write(folder.0.join(PREVIOUS_FILE), "the one before").unwrap();
    folder.fill(limit + 1);
    log.write(Level::Info, "new");
    let moved = format!(
        "{TIME} INFO log: bale.log passed 1024 KiB; earlier lines are in bale.1.log\r\n{line}"
    );
    assert_eq!(folder.read(FILE), Some(moved));
    assert_eq!(folder.read(PREVIOUS_FILE).unwrap().len(), limit + 1);
    // What is said of the file isn't one of the app's lines.
    assert_eq!(log.since(0).1, 1);
}

#[test]
fn a_file_that_cannot_be_moved_goes_on_past_the_limit() {
    let folder = Folder::new("in-use");
    // Nothing can be moved onto a folder.
    fs::create_dir(folder.0.join(PREVIOUS_FILE)).unwrap();
    let limit = MAX_BYTES as usize;
    folder.fill(limit + 1);
    folder.log(Build::Debug).write(Level::Info, "new");
    let text = folder.read(FILE).unwrap();
    assert!(text.ends_with(&format!("x{TIME} INFO new\r\n")));
}

#[test]
fn a_log_without_a_file_harms_nobody() {
    let missing = Path::new("/no/such/folder").to_path_buf();
    let log = AppLog::new(Build::Debug, Some(missing), on_time);
    log.write(Level::Info, "one");
    log.lines(&["two", "three"]);
    assert_eq!(log.since(1).0.len(), 2);
}
