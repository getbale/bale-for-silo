//! The reader for a server without range support: its one body is read on, skipped forward or opened again from the start.

use std::io::Read;
use std::sync::atomic::Ordering;

use super::{RangeStream, StreamError, lock, parse_content_range};

const FORWARD_SKIP_LIMIT: u64 = 256 * 1024;

/// The body and how far into it we have read.
pub(super) struct Sequential {
    pub(super) body: Option<Box<dyn Read + Send>>,
    pub(super) position: u64,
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
        let response = shared.request("bytes=0-")?;
        let content_range = response
            .headers()
            .get("content-range")
            .and_then(|value| value.to_str().ok());
        let content_length = response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok());
        let valid_range = response.status().as_u16() == 206
            && parse_content_range(content_range, 0) == Some((shared.length - 1, shared.length));
        let valid_full_body =
            response.status().as_u16() == 200 && content_length == Some(shared.length);
        if !valid_range && !valid_full_body {
            return Err(StreamError::InvalidRange);
        }
        sequential.body = Some(Box::new(
            response
                .into_body()
                .into_with_config()
                .limit(u64::MAX)
                .reader(),
        ));
        sequential.position = 0;
        Ok(())
    }
}
