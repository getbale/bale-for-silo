//! Reads what bale_gpu notes of each picture that a film's source hands to Media Foundation: how many came too late, how far ahead of
//! the clock they are, the trace of the late ones (`frame-trace`) and the frame log's lines. One thread looks at it all the
//! time ([`FrameReading::look`]), so that a picture's delivery never waits for any of this.

use bale_core::frames::{DeliverySnapshot, Environment, FrameProcessor, FrameRecord};

use super::frame_log;

/// bale_gpu's own observer of a source. Answers are HRESULTs.
pub trait Observer {
    fn status(&self) -> i32;
    /// Moves what waits into `records`. How many that were, and how many were lost for want of room.
    fn drain(&self, records: &mut [FrameRecord]) -> (usize, u64);
    /// A seek begins or is over.
    fn mark_seek(&self, runs: bool) -> i32;
}

/// How often the thread looks at the program, in milliseconds.
pub const LOOK_MS: u64 = 25;
/// How often it reads the pictures.
const DRAIN_MS: f64 = 250.0;
/// How many looks are kept: a picture is held against the one at its time.
const LOOKS: usize = 512;
const RECORDS: usize = 512;
/// Lines that nobody has written yet. What comes on top is only counted.
const LONGEST_BACKLOG: usize = 16_384;
const E_FAIL: i32 = 0x8000_4005_u32.cast_signed();

pub struct FrameReading<O> {
    /// None: it failed, or the film is closing.
    observer: Option<O>,
    processor: FrameProcessor,
    records: Vec<FrameRecord>,
    drained_ms: f64,
    waiting: Vec<FrameRecord>,
    lost: u64,
}

impl<O: Observer> FrameReading<O> {
    pub fn new(observer: O, now: Environment) -> Self {
        let mut processor = FrameProcessor::new(LOOKS, false);
        processor.add_snapshot(now);
        Self {
            observer: Some(observer),
            processor,
            records: vec![FrameRecord::default(); RECORDS],
            drained_ms: now.now_milliseconds,
            waiting: Vec::new(),
            lost: 0,
        }
    }

    /// The thread's look. False: there is nothing to look at any more. Err: why, once.
    pub fn look(&mut self, now: Environment) -> Result<bool, i32> {
        if self.observer.is_none() {
            return Ok(false);
        }
        self.processor.add_snapshot(now);
        if now.now_milliseconds - self.drained_ms >= DRAIN_MS {
            self.drain()?;
            self.drained_ms = now.now_milliseconds;
        }
        Ok(true)
    }

    /// Err: it failed just now. Nothing is said of the frames from then on.
    fn drain(&mut self) -> Result<(), i32> {
        let drained = self.drain_all();
        if drained.is_err() {
            self.observer = None;
        }
        drained
    }

    fn drain_all(&mut self) -> Result<(), i32> {
        let Some(observer) = &self.observer else {
            return Ok(());
        };
        let status = || match observer.status() {
            0 => Ok(()),
            failed => Err(failed),
        };
        status()?;
        loop {
            let (count, dropped) = observer.drain(&mut self.records);
            // A seek's mark may be among the lost ones, and all that follows would be wrong without a sign of it.
            if dropped != 0 {
                return Err(E_FAIL);
            }
            for record in self.records.iter().take(count) {
                self.processor.process(record);
                if self.waiting.len() < LONGEST_BACKLOG {
                    self.waiting.push(*record);
                } else {
                    self.lost += 1;
                }
            }
            if count < RECORDS {
                return status();
            }
        }
    }

    /// The frame log's lines since the last call.
    pub fn take_lines(&mut self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .waiting
            .drain(..)
            .map(|r| frame_log::line(&r))
            .collect();
        let lost = std::mem::take(&mut self.lost);
        if lost != 0 {
            lines.push(format!(
                "frame-log: {lost} records dropped (the log writer fell behind)"
            ));
        }
        lines
    }

    /// `position`: the player's, in units of 100 ns.
    pub fn read(&mut self, position: i64, now_ms: i64) -> Result<Option<DeliverySnapshot>, i32> {
        if self.observer.is_none() {
            return Ok(None);
        }
        self.drain()?;
        Ok(self.processor.read(position, now_ms))
    }

    /// The frames of a seek don't count.
    pub fn mark_seek(&mut self, runs: bool) -> Result<(), i32> {
        let Some(observer) = &self.observer else {
            return Ok(());
        };
        match observer.mark_seek(runs) {
            0 => Ok(()),
            failed => {
                self.observer = None;
                Err(failed)
            }
        }
    }

    /// The trace of the late frames, which begins anew with `resets`.
    pub fn trace(&mut self, resets: bool) -> Result<String, i32> {
        // What came before the reset mustn't show up after it.
        self.drain()?;
        if self.observer.is_none() {
            return Ok("frame delivery unavailable\n".to_owned());
        }
        if resets {
            self.processor.reset_trace();
        }
        Ok(self.processor.describe_trace())
    }

    /// Reads the last pictures, and lets the observer go before the film closes.
    pub fn end(&mut self) -> Result<(), i32> {
        let drained = self.drain();
        self.observer = None;
        drained
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use super::*;

    const FRAME: i64 = 400_000;

    #[derive(Default)]
    struct State {
        waiting: VecDeque<FrameRecord>,
        dropped: u64,
        status: i32,
        marks: Vec<bool>,
        reads: usize,
        is_gone: bool,
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<State>>);

    struct Held(Fake);

    impl Drop for Held {
        fn drop(&mut self) {
            self.0.0.borrow_mut().is_gone = true;
        }
    }

    impl Observer for Held {
        fn status(&self) -> i32 {
            self.0.0.borrow().status
        }

        fn drain(&self, records: &mut [FrameRecord]) -> (usize, u64) {
            let mut state = self.0.0.borrow_mut();
            state.reads += 1;
            let count = records.len().min(state.waiting.len());
            for (place, record) in records.iter_mut().zip(state.waiting.drain(..count)) {
                *place = record;
            }
            (count, state.dropped)
        }

        fn mark_seek(&self, runs: bool) -> i32 {
            let mut state = self.0.0.borrow_mut();
            state.marks.push(runs);
            state.status
        }
    }

    fn at(ms: f64) -> Environment {
        Environment {
            now_milliseconds: ms,
            ..Environment::default()
        }
    }

    fn reading() -> (Fake, FrameReading<Held>) {
        let fake = Fake::default();
        let held = Held(fake.clone());
        (fake, FrameReading::new(held, at(1000.0)))
    }

    /// The picture of this number, delivered while the clock was `late` frames past it.
    fn picture(number: i64, late: i64) -> FrameRecord {
        FrameRecord {
            kind: 1,
            flags: 1,
            now_milliseconds: 1000.0 + number as f64 * 40.0,
            timestamp: number * FRAME,
            duration: FRAME,
            position: (number + late) * FRAME,
        }
    }

    #[test]
    fn pictures_are_read_four_times_a_second_and_become_lines() {
        let (fake, mut reading) = reading();
        fake.0
            .borrow_mut()
            .waiting
            .extend([picture(0, 0), picture(1, 0)]);
        assert_eq!(reading.look(at(1249.0)), Ok(true));
        assert_eq!(fake.0.borrow().reads, 0);
        assert_eq!(reading.take_lines(), [""; 0]);
        assert_eq!(reading.look(at(1250.0)), Ok(true));
        let lines = reading.take_lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].starts_with("frame: t=1040.000 pts=400000 dur=400000 pos=400000 "));
        assert_eq!(reading.take_lines(), [""; 0]);
        // The next look counts from this one.
        assert_eq!(reading.look(at(1499.0)), Ok(true));
        assert_eq!(fake.0.borrow().reads, 1);
    }

    #[test]
    fn late_pictures_are_counted_and_traced() {
        let (fake, mut reading) = reading();
        let pictures = [picture(0, 0), picture(1, 0), picture(2, 1)];
        fake.0.borrow_mut().waiting.extend(pictures);
        let read = reading.read(2 * FRAME, 1100).unwrap().unwrap();
        assert_eq!((read.late_frames, read.total_frames_delivered), (1, 3));
        assert!((read.delivered_ahead_seconds - 0.04).abs() < 1e-9);
        let trace = reading.trace(false).unwrap();
        assert!(trace.starts_with("samples=3 late=1 "), "{trace}");
        // What waited when it was reset doesn't show up after it.
        fake.0.borrow_mut().waiting.push_back(picture(3, 1));
        assert!(
            reading
                .trace(true)
                .unwrap()
                .starts_with("samples=0 late=0 ")
        );
    }

    #[test]
    fn a_full_buffer_is_read_to_its_end() {
        let (fake, mut reading) = reading();
        let pictures = (0..1024).map(|number| picture(number, 0));
        fake.0.borrow_mut().waiting.extend(pictures);
        assert_eq!(reading.look(at(1250.0)), Ok(true));
        assert_eq!(fake.0.borrow().reads, 3);
        assert_eq!(reading.take_lines().len(), 1024);
    }

    #[test]
    fn a_log_that_falls_behind_says_so() {
        let (fake, mut reading) = reading();
        let pictures = (0..16_386).map(|number| picture(number, 0));
        fake.0.borrow_mut().waiting.extend(pictures);
        assert_eq!(reading.look(at(1250.0)), Ok(true));
        let lines = reading.take_lines();
        assert_eq!(lines.len(), 16_385);
        let last = "frame-log: 2 records dropped (the log writer fell behind)";
        assert_eq!(lines[16_384], last);
        assert_eq!(reading.take_lines(), [""; 0]);
    }

    #[test]
    fn a_failure_is_told_once_and_ends_it() {
        type Breaks = fn(&mut State);
        let breaks: [(Breaks, i32); 2] = [
            (|state| state.dropped = 1, E_FAIL),
            (|state| state.status = -5, -5),
        ];
        for (breaks, code) in breaks {
            let (fake, mut reading) = reading();
            fake.0.borrow_mut().waiting.push_back(picture(0, 0));
            breaks(&mut fake.0.borrow_mut());
            assert_eq!(reading.look(at(1250.0)), Err(code));
            assert!(fake.0.borrow().is_gone);
            assert_eq!(reading.look(at(1500.0)), Ok(false));
            assert_eq!(reading.read(0, 1500), Ok(None));
            assert_eq!(reading.mark_seek(true), Ok(()));
            assert_eq!(
                reading.trace(false).unwrap(),
                "frame delivery unavailable\n"
            );
            assert_eq!(reading.end(), Ok(()));
        }
    }

    #[test]
    fn a_seek_is_marked() {
        let (fake, mut reading) = reading();
        assert_eq!(reading.mark_seek(true), Ok(()));
        assert_eq!(reading.mark_seek(false), Ok(()));
        assert_eq!(fake.0.borrow().marks, [true, false]);
        fake.0.borrow_mut().status = -7;
        assert_eq!(reading.mark_seek(true), Err(-7));
        assert_eq!(reading.read(0, 0), Ok(None));
    }

    #[test]
    fn the_last_pictures_are_read_before_the_film_closes() {
        let (fake, mut reading) = reading();
        fake.0.borrow_mut().waiting.push_back(picture(0, 0));
        assert_eq!(reading.end(), Ok(()));
        assert!(fake.0.borrow().is_gone);
        assert_eq!(reading.take_lines().len(), 1);
    }
}
