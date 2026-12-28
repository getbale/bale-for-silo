//! Nothing can be drawn, such as without a graphics device (behavior-spec ST-6): all that is left to say so is the system's own
//! dialog, with a Retry. When it is due is `bale_app::program::drawing`'s.

use std::cell::RefCell;

use bale_app::program::drawing::{HEADING, RETRY};
use windows::UI::Popups::{IUICommand, MessageDialog, UICommand};
use windows_core::{HSTRING, Result};
use windows_future::{AsyncOperationCompletedHandler, AsyncStatus, IAsyncOperation};

use crate::window::window;
use crate::{log, thread};

thread_local! {
    /// While it shows, with a number of its own.
    static SHOWN: RefCell<Shown> = RefCell::default();
}

#[derive(Default)]
struct Shown {
    last: u64,
    dialog: Option<IAsyncOperation<IUICommand>>,
}

/// Shows it, or takes it away again, after this turn: the system shows none before the window is in front.
pub fn update() {
    thread::post("what can't be drawn", || {
        let has_failed = window().is_some_and(|window| window.drawing.borrow().has_failed());
        let is_shown = SHOWN.with_borrow(|shown| shown.dialog.is_some());
        if has_failed && !is_shown {
            log::write("nothing can be drawn: the system's dialog says so");
            // Tried again when the window comes to the front.
            log::or_say("the system's dialog", show());
        } else if !has_failed && let Some(dialog) = take() {
            log::or_say("the system's dialog", dialog.Cancel());
        }
    });
}

fn take() -> Option<IAsyncOperation<IUICommand>> {
    SHOWN.with_borrow_mut(|shown| shown.dialog.take())
}

fn show() -> Result<()> {
    let dialog = MessageDialog::Create(&HSTRING::from(HEADING))?;
    dialog
        .Commands()?
        .Append(&UICommand::Create(&HSTRING::from(RETRY))?)?;
    let shown = dialog.ShowAsync()?;
    let number = SHOWN.with_borrow_mut(|now| {
        now.last += 1;
        now.dialog = Some(shown.clone());
        now.last
    });
    // It may come from another thread.
    shown.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, status| {
        thread::post("Retry", move || closed(number, status));
        Ok(())
    }))
}

fn closed(number: u64, status: AsyncStatus) {
    // One that was taken away is nobody's any more.
    let is_this = SHOWN.with_borrow(|shown| shown.last == number && shown.dialog.is_some());
    if !is_this {
        return;
    }
    take();
    if status != AsyncStatus::Completed {
        log::write(&format!("the system's dialog ended: {status:?}"));
        return;
    }
    log::write("Retry");
    if let Some(window) = window() {
        let next = window.drawing.borrow_mut().retry();
        window.does(next);
    }
}
