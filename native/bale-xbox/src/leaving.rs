//! Leaving Bale and coming back: what the system says, from whichever thread, goes to `bale_app::coming_back` on the window's.
//! Each time that the system waits it hears once that it needn't any longer (`bale_app::program::leaves`).

use std::rc::Rc;

use bale_app::coming_back::Event;
use bale_app::program::leaves::Waiting;
use bale_native::program::window as pages;
use windows::ApplicationModel::Core::CoreApplication;
use windows::ApplicationModel::{
    EnteredBackgroundEventArgs, SuspendingEventArgs, SuspendingOperation,
};
use windows::Foundation::{Deferral, EventHandler};
use windows::UI::Core::CoreWindow;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_core::{Ref, Result};

use crate::window::{Window, window};
use crate::{log, players, thread};

/// From the first moment on: the system may speak before there is a window.
pub fn listen() -> Result<()> {
    CoreApplication::Suspending(&EventHandler::new(|_, args: Ref<SuspendingEventArgs>| {
        suspending(args.ok()?.SuspendingOperation()?)
    }))?;
    CoreApplication::Resuming(&EventHandler::new(|_, _| {
        log::write("resuming");
        thread::run("resuming", resuming);
        Ok(())
    }))?;
    CoreApplication::EnteredBackground(&EventHandler::new(
        |_, args: Ref<EnteredBackgroundEventArgs>| entered_background(args.ok()?.GetDeferral()?),
    ))?;
    CoreApplication::LeavingBackground(&EventHandler::new(|_, _| {
        log::write("leaving the background");
        thread::run("leaving the background", || {
            pages::system(Event::LeftBackground);
        });
        Ok(())
    }))?;
    Ok(())
}

fn entered_background(deferral: Deferral) -> Result<()> {
    log::write("entered the background");
    let waiting = Waiting::new(move || completed("the background", deferral.Complete()));
    thread::run("entered the background", move || {
        leave(waiting, |leave| Event::EnteredBackground { leave });
    });
    Ok(())
}

fn suspending(operation: SuspendingOperation) -> Result<()> {
    log::write("suspending");
    let deferral = operation.GetDeferral()?;
    let waiting = Waiting::new(move || completed("the suspend", deferral.Complete()));
    // The film has a time of its own to close. It is asked for now: later there may be nothing left that waits.
    let deferral = operation.GetDeferral()?;
    let film = Waiting::new(move || completed("the film", deferral.Complete()));
    thread::run("suspending", move || {
        leave(waiting, |leave| Event::Suspending {
            leave,
            time_left_ms: time_left_ms(&operation),
        });
        players::suspending(film);
    });
    Ok(())
}

fn completed(what: &str, done: Result<()>) {
    match done {
        Ok(()) => log::write(&format!("the system needn't wait: {what}")),
        Err(error) => log::failed(what, &error),
    }
}

/// Until the system stops waiting.
fn time_left_ms(operation: &SuspendingOperation) -> u64 {
    // SAFETY: it only gives the time.
    let FILETIME {
        dwLowDateTime,
        dwHighDateTime,
    } = unsafe { GetSystemTimeAsFileTime() };
    let now = i64::from(dwHighDateTime) << 32 | i64::from(dwLowDateTime);
    // Both count units of 100 ns since 1601.
    let deadline = operation.Deadline();
    deadline.map_or(0, |deadline| {
        u64::try_from((deadline.UniversalTime - now) / 10_000).unwrap_or(0)
    })
}

/// It can still be off screen. After what waits in the thread's queue, as in the app in C#.
fn resuming() {
    thread::post("resuming", || {
        let core = CoreWindow::GetForCurrentThread();
        let is_visible = core.and_then(|core| core.Visible()).unwrap_or(false);
        pages::system(Event::Resuming { is_visible });
    });
    players::resuming();
}

fn leave(waiting: Waiting, happened: impl FnOnce(u64) -> Event) {
    let Some(window) = window() else {
        // Remembered, but nothing comes of it: it ends with `waiting`.
        pages::system(happened(0));
        return;
    };
    let leave = window.leaves.borrow_mut().begin(waiting);
    if !pages::system(happened(leave)) {
        end(&window, leave);
    }
}

/// The system needn't wait for this any longer.
pub fn end(window: &Rc<Window>, leave: u64) {
    let waiting = window.leaves.borrow_mut().take(leave);
    if let Some(waiting) = waiting {
        waiting.end();
    }
}

/// There is no garbage to collect here: what a film leaves goes with it.
pub fn collected(leave: u64) {
    if !pages::system(Event::Collected { leave })
        && let Some(window) = window()
    {
        end(&window, leave);
    }
}
