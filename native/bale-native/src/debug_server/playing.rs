//! The player for the commands that read it or have it do one thing (`bale_app::debug_server::playing`).

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use bale_app::debug_server::answer::{Answer, UNAVAILABLE};
use bale_app::debug_server::playing::{Playing, Reads, Said};
use bale_app::debug_server::suboverlay::{Drawn, Subtitles};
use bale_app::player_flow::debug::{Command, NO_PIPELINE};

use super::Server;
use super::ui_thread::ask;
use crate::abi::player::{self, debug_commands};

/// As long as a host has for its answers. The script stops waiting much sooner.
const LONGEST: Duration = Duration::from_secs(15 * 60);

impl Playing for Server {
    fn read_player(&self, what: Reads) -> Result<Said, Answer> {
        ask(&self.ui, move || player::says(what))
    }

    fn player_rows(&self) -> Result<Option<Vec<(String, String)>>, Answer> {
        ask(&self.ui, player::rows)
    }

    fn show_other_rows(&self) -> Result<(), Answer> {
        ask(&self.ui, player::show_other_rows)
    }

    fn frame_trace(&self, resets: bool) -> Result<Option<String>, Answer> {
        ask(&self.ui, move || player::frame_trace(resets))
    }

    fn draw_subtitles(&self, subtitles: Option<Subtitles>) -> Result<Option<Drawn>, Answer> {
        ask(&self.ui, move || player::draw_subtitles(subtitles.as_ref()))
    }

    fn order_player(&self, command: Command) -> Result<Option<Answer>, Answer> {
        let (sender, answer) = channel();
        let begins = move || {
            let player = player::coming().map(|player| player.number);
            player.inspect(|player| debug_commands::command(*player, command, sender))
        };
        if ask(&self.ui, begins)?.is_none() {
            return Ok(None);
        }
        Ok(Some(match answer.recv_timeout(LONGEST) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Disconnected) => Answer::conflict(NO_PIPELINE),
            Err(RecvTimeoutError::Timeout) => {
                Answer::text(UNAVAILABLE, "the player did not answer\n")
            }
        }))
    }
}
