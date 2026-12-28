//! What the tools for films, sound and memory need of the program around the debug server.

use super::av1::Rav1gFound;
use super::decoder_log::DecoderLog;
use super::film_switches::FilmSwitches;

pub trait Media {
    // ---- The next films

    fn film_switches(&self) -> &FilmSwitches;
    fn decoder_log(&self) -> &DecoderLog;
    /// FFmpegInteropX's version.
    fn wrapper(&self) -> String;
    fn rav1g(&self) -> Rav1gFound;
    /// rav1g is made ready for its first film at once.
    fn warm_rav1g(&self);
}
