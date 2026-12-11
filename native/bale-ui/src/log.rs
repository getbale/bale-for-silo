//! The app's log: a ring in memory (the debug server's `/log`) and, once it is known where, a file.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

const RING: usize = 500;

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static LOG: Mutex<Log> = Mutex::new(Log {
    lines: VecDeque::new(),
    file: None,
});

struct Log {
    lines: VecDeque<String>,
    file: Option<File>,
}

impl Log {
    fn push(&mut self, line: String) {
        if let Some(file) = &mut self.file {
            let _ = writeln!(file, "{line}");
        }
        if self.lines.len() == RING {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }
}

fn log() -> MutexGuard<'static, Log> {
    // A panic while a line was being written must not silence the log that reports it.
    LOG.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn write(message: &str) {
    let seconds = START.elapsed().as_secs_f64();
    log().push(format!("{seconds:9.3} {message}"));
}

/// Writes to `path` from now on, starting with the lines so far.
pub fn open(path: &Path) -> std::io::Result<()> {
    let mut file = File::create(path)?;
    let mut log = log();
    for line in &log.lines {
        writeln!(file, "{line}")?;
    }
    log.file = Some(file);
    Ok(())
}

pub fn lines() -> Vec<String> {
    log().lines.iter().cloned().collect()
}

/// Logs every panic before it ends the process.
pub fn install_panic_hook() {
    LazyLock::force(&START);
    std::panic::set_hook(Box::new(|info| write(&format!("PANIC: {info}"))));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_bounded_ring_and_copies_it_to_the_file() {
        let path = std::env::temp_dir().join(format!("bale-ui-log-{}.txt", std::process::id()));
        for i in 0..RING + 5 {
            write(&format!("line {i}"));
        }
        open(&path).unwrap();
        write("after");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(lines().len(), RING);
        assert!(text.ends_with("after\n"));
        assert!(!text.contains("line 4\n"));
        assert!(text.contains("line 5\n"));
    }
}
