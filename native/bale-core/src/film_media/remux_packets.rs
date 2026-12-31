//! A progressive remux as HuitzilAV's MP4 demuxer reads it: one response, only forwards.

use std::sync::Arc;

use huitzil_core::{ByteSource, IoError};
use huitzil_packet_source::{FileConfig, FileFormat};

use crate::film_reader::Packets;
use crate::progressive_stream::{NoBytes, ProgressiveStream};

/// The remux's packets from its start, without having read anything yet.
pub(super) fn of(stream: &Arc<ProgressiveStream>) -> Result<Arc<Packets>, i32> {
    let bytes = RemuxBytes {
        stream: Arc::clone(stream),
        at: 0,
    };
    let interrupted = Arc::downgrade(stream);
    let interrupt = move |on| {
        if let Some(stream) = interrupted.upgrade() {
            stream.interrupt(on);
        }
    };
    let config = FileConfig {
        format: FileFormat::Mp4,
        start_us: 0,
        subtitle_track: None,
    };
    Packets::of(bytes, interrupt, config)
}

struct RemuxBytes {
    stream: Arc<ProgressiveStream>,
    /// How much of it has been read.
    at: u64,
}

impl RemuxBytes {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, IoError> {
        let count = self.stream.try_read(buffer).map_err(|why| match why {
            NoBytes::Interrupted => IoError::Interrupted,
            NoBytes::Closed => IoError::Aborted,
            // The connection's fault: the player asks the server for the rest.
            NoBytes::Broken => IoError::Other("the response broke off".into()),
        })?;
        self.at += count as u64;
        Ok(count)
    }

    /// False: the data ends before `offset`.
    fn skip_to(&mut self, offset: u64) -> Result<bool, IoError> {
        let mut skipped = [0; 4096];
        while self.at < offset {
            let left = (offset - self.at).min(skipped.len() as u64) as usize;
            if self.read(&mut skipped[..left])? == 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl ByteSource for RemuxBytes {
    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, IoError> {
        if offset < self.at {
            return Err(IoError::Other("a remux only goes forwards".into()));
        }
        if self.skip_to(offset)? {
            self.read(buffer)
        } else {
            Ok(0)
        }
    }

    fn size(&self) -> Option<u64> {
        None
    }

    fn seekable(&self) -> bool {
        false
    }
}
