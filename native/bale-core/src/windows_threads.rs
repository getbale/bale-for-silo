//! Which threads may call Windows' objects.

use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows_core::Result;

/// Lets any thread call Windows. Most of Rust's own never joined COM: this keeps the process's shared apartment, which such a
/// thread then belongs to, for as long as the app runs. Everything that calls Windows from a thread of its own calls this
/// first; once is enough, and more do no harm.
pub fn join() -> Result<()> {
    static JOINED: std::sync::OnceLock<Result<()>> = std::sync::OnceLock::new();
    // SAFETY: it needs nothing of the calling thread, and its cookie is only for giving the apartment up again.
    let join = || unsafe { CoIncrementMTAUsage() }.map(drop);
    JOINED.get_or_init(join).clone()
}
