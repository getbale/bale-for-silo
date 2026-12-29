//! The one view of a page kind, owned by the UI thread: the callbacks the system takes (timers, animation ends,
//! dispatched work) must be `Send` and so cannot hold it, and reach it through `with` instead.

/// Declares a page's slot in the calling module: `install`, `uninstall`, `installed` and `with` for `$view`, which has
/// a `recover(&mut self)` that rebuilds it when the graphics device was lost.
macro_rules! page_slot {
    ($view:ty) => {
        thread_local! {
            static VIEW: ::std::cell::RefCell<Option<$view>> = const { ::std::cell::RefCell::new(None) };
        }

        /// Makes `view` the page of this thread.
        pub fn install(view: $view) {
            VIEW.set(Some(view));
        }

        /// Ends the page of this thread, and takes its visuals out of the host's.
        pub fn uninstall() {
            // Dropped outside the borrow: the page's last calls may come back here.
            let view = VIEW.with(|slot| slot.try_borrow_mut().ok().and_then(|mut slot| slot.take()));
            let dropped = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| drop(view)));
            if dropped.is_err() {
                $crate::log::failure("closing the page panicked");
            }
        }

        /// Whether this thread has a page.
        pub fn installed() -> bool {
            VIEW.with(|slot| slot.try_borrow().is_ok_and(|slot| slot.is_some()))
        }

        /// Runs `work` on the page of this thread. A failure is logged, and rebuilds the page when the device is lost.
        /// A panic ends the page alone, where the build unwinds: the host of the DLL must survive it.
        pub fn with<R>(
            what: &str,
            work: impl FnOnce(&mut $view) -> ::windows_core::Result<R>,
        ) -> Option<R> {
            ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| run(what, work)))
                .unwrap_or_else(|_| {
                    $crate::log::failure(&format!("{what} panicked: closing the page"));
                    uninstall();
                    None
                })
        }

        fn run<R>(
            what: &str,
            work: impl FnOnce(&mut $view) -> ::windows_core::Result<R>,
        ) -> Option<R> {
            VIEW.with(|slot| {
                let Ok(mut slot) = slot.try_borrow_mut() else {
                    $crate::log::write(&format!("{what}: the page is busy"));
                    return None;
                };
                let view = slot.as_mut()?;
                match work(view) {
                    Ok(value) => Some(value),
                    Err(error) => {
                        $crate::log::failed(&format!("{what} failed"), &error);
                        view.recover();
                        None
                    }
                }
            })
        }
    };
}

pub(crate) use page_slot;
