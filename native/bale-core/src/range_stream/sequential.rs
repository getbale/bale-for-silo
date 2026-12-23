//! The reader for a server without range support: its one body is read on, skipped forward or opened again from the start.

use std::io::Read;
use std::sync::atomic::Ordering;

use super::{RangeStream, StreamError, body_of, length_of, lock, range_of};

const FORWARD_SKIP_LIMIT: u64 = 256 * 1024;

/// The body and how far into it we have read.
#[derive(Default)]
pub(super) struct Sequential {
    pub(super) body: Option<Box<dyn Read + Send>>,
    position: u64,
}

impl RangeStream {
    pub(super) fn read_sequential(
        &self,
        position: u64,
        buffer: &mut [u8],
    ) -> Result<usize, StreamError> {
        let mut sequential = lock(&self.sequential);
        let forward = position.checked_sub(sequential.position);
        if sequential.body.is_none() || forward.is_none_or(|forward| forward > FORWARD_SKIP_LIMIT) {
            self.reopen(&mut sequential)?;
        }
        let mut attempt = 0;
        loop {
            match self.read_sequential_once(&mut sequential, position, buffer) {
                Err(StreamError::Disposed) => return Err(StreamError::Disposed),
                Err(_) if attempt == 0 => {
                    attempt += 1;
                    self.reopen(&mut sequential)?;
                }
                result => return result,
            }
        }
    }

    fn read_sequential_once(
        &self,
        sequential: &mut Sequential,
        position: u64,
        buffer: &mut [u8],
    ) -> Result<usize, StreamError> {
        let shared = &self.shared;
        if shared.disposed.load(Ordering::Acquire) {
            return Err(StreamError::Disposed);
        }
        let mut skip = [0u8; 32 * 1024];
        while sequential.position < position {
            let body = sequential.body.as_mut().ok_or(StreamError::Disposed)?;
            let wanted = (skip.len() as u64).min(position - sequential.position) as usize;
            let count = shared.read_network(body.as_mut(), &mut skip[..wanted])?;
            if count == 0 {
                return Err(StreamError::ShortBody);
            }
            sequential.position += count as u64;
        }
        let wanted = (buffer.len() as u64).min(shared.length - position) as usize;
        let body = sequential.body.as_mut().ok_or(StreamError::Disposed)?;
        let count = shared.read_network(body.as_mut(), &mut buffer[..wanted])?;
        if count == 0 {
            return Err(StreamError::ShortBody);
        }
        sequential.position += count as u64;
        Ok(count)
    }

    /// A 200 at open means ranges are unsupported: reopen at zero and let the skip reader advance,
    /// rather than mistaking a full body for a ranged one.
    fn reopen(&self, sequential: &mut Sequential) -> Result<(), StreamError> {
        let shared = &self.shared;
        sequential.body = None;
        if shared.disposed.load(Ordering::Acquire) {
            return Err(StreamError::Disposed);
        }
        let answer = shared.request("bytes=0-")?;
        let whole = match answer.status().as_u16() {
            206 => range_of(&answer, 0) == Some((shared.length - 1, shared.length)),
            200 => length_of(&answer) == Some(shared.length),
            _ => false,
        };
        if !whole {
            return Err(StreamError::InvalidRange);
        }
        sequential.body = Some(body_of(answer));
        sequential.position = 0;
        Ok(())
    }
}
