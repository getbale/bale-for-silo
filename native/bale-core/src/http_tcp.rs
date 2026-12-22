//! Adapts the winning socket to ureq. Its own TcpTransport is private.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ureq::Error;
use ureq::unversioned::transport::{Buffers, LazyBuffers, NextTimeout, Transport};

#[derive(Debug)]
pub(crate) struct TcpTransport {
    stream: Arc<TcpStream>,
    buffers: LazyBuffers,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
}

impl TcpTransport {
    pub(crate) fn new(stream: Arc<TcpStream>, buffers: LazyBuffers) -> Self {
        Self {
            stream,
            buffers,
            read_timeout: None,
            write_timeout: None,
        }
    }
}

impl Transport for TcpTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        let timeout = timeout.for_write();
        let remaining = io_timeout(timeout)?;
        if remaining != self.write_timeout {
            self.stream.set_write_timeout(remaining)?;
            self.write_timeout = remaining;
        }
        (&*self.stream)
            .write_all(&self.buffers.output()[..amount])
            .map_err(|error| transfer_error(error, timeout))
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        let timeout = timeout.for_read();
        let budget = io_timeout(timeout)?;
        let started = Instant::now();
        let mut remaining = budget;
        loop {
            if remaining != self.read_timeout {
                self.stream.set_read_timeout(remaining)?;
                self.read_timeout = remaining;
            }
            match (&*self.stream).read(self.buffers.input_append_buf()) {
                Ok(amount) => {
                    self.buffers.input_appended(amount);
                    return Ok(amount != 0);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                    remaining = budget.map(|budget| budget.saturating_sub(started.elapsed()));
                    if remaining == Some(Duration::ZERO) {
                        return Err(Error::Timeout(timeout.reason));
                    }
                }
                Err(error) => return Err(transfer_error(error, timeout)),
            }
        }
    }

    fn is_open(&mut self) -> bool {
        self.stream.set_nonblocking(true).is_ok()
            && self
                .stream
                .peek(&mut [0])
                .is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock)
            && self.stream.set_nonblocking(false).is_ok()
    }
}

fn io_timeout(timeout: NextTimeout) -> Result<Option<Duration>, Error> {
    if timeout.after.is_zero() {
        return Err(Error::Timeout(timeout.reason));
    }
    Ok(timeout.not_zero().map(|after| *after))
}

fn transfer_error(error: io::Error, timeout: NextTimeout) -> Error {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Error::Timeout(timeout.reason),
        _ => Error::Io(error),
    }
}
