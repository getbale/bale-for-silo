//! Where FFmpeg's and FFmpegInteropX's own lines go. FFmpeg names the film's address in some of them, so a viewer's build turns
//! them off, and a debug build lets only Bale's own diagnostics through ([`DecoderLog`]).
//!
//! [`DecoderLog`]: bale_app::debug_server::decoder_log::DecoderLog

use std::sync::Once;

use bale_core::ffmpeginteropx_bindings::{FFmpegInteropLogging, ILogProvider};

use crate::app_log;

/// Before the first film opens. Once: the decoders' threads use what was given here for as long as they run.
pub fn begin() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if let Err(error) = give_provider() {
            app_log::info(&format!("FFmpeg's log 0x{:08X}", error.code().0));
        }
    });
}

#[cfg(not(feature = "debug-probes"))]
fn give_provider() -> windows_core::Result<()> {
    FFmpegInteropLogging::SetLogProvider(None::<&ILogProvider>)
}

#[cfg(feature = "debug-probes")]
fn give_provider() -> windows_core::Result<()> {
    use bale_core::ffmpeginteropx_bindings::LogLevel;

    FFmpegInteropLogging::SetLogLevel(LogLevel::Info)?;
    let provider: ILogProvider = provider::Provider.into();
    FFmpegInteropLogging::SetLogProvider(&provider)
}

#[cfg(feature = "debug-probes")]
mod provider {
    use std::panic::catch_unwind;

    use bale_core::ffmpeginteropx_bindings::{ILogProvider, ILogProvider_Impl, LogLevel};
    use windows_core::{HSTRING, implement};

    use crate::abi::debug_server::media;
    use crate::app_log;

    #[implement(ILogProvider)]
    pub struct Provider;

    impl ILogProvider_Impl for Provider_Impl {
        /// On a decoder's thread, which must not hear of anything that goes wrong here.
        fn Log(&self, _: LogLevel, message: &HSTRING) -> windows_core::Result<()> {
            let line = message.to_string_lossy();
            _ = catch_unwind(|| {
                if let Some(line) = media::decoder_log().hears(&line) {
                    app_log::info(&line);
                }
            });
            Ok(())
        }
    }
}
