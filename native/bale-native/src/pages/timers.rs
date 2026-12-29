//! The waits of the pages and of the layer over them.

use std::time::Duration;

use crate::app_log;
use windows::Foundation::TypedEventHandler;
use windows::System::{DispatcherQueue, DispatcherQueueTimer};

/// One timer, which runs once at a time and ends with this.
pub struct Waiting {
    timer: DispatcherQueueTimer,
    /// Of the wait that runs, or ran last.
    pub ticket: u64,
}

impl Waiting {
    /// `over` runs on this thread each time a wait is over.
    pub fn new(over: impl Fn() + Send + 'static) -> windows_core::Result<Self> {
        let timer = DispatcherQueue::GetForCurrentThread()?.CreateTimer()?;
        timer.SetIsRepeating(false)?;
        timer.Tick(&TypedEventHandler::new(move |_, _| {
            over();
            Ok(())
        }))?;
        Ok(Self { timer, ticket: 0 })
    }

    /// Waits from now on, whether or not it waits already.
    pub fn start(&mut self, ticket: u64, after: Duration) -> windows_core::Result<()> {
        self.ticket = ticket;
        self.timer.Stop()?;
        self.timer.SetInterval(after.into())?;
        self.timer.Start()
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Err(error) = self.timer.Stop() {
            app_log::failed("a timer doesn't stop", &error);
        }
    }
}
