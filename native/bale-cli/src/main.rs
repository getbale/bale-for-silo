//! Developer tool: runs Bale's requests and rules (native/bale-core, native/bale-app) against a real Silo server from a
//! computer, without an Xbox. `bale-cli` alone prints what it can do.
//!
//!   cargo run --manifest-path native/bale-cli/Cargo.toml -- <command> ...

mod calendar;
mod container_census;
mod failure;
mod libraries;
mod pages;
mod play_plan;
mod session;
mod setting;
mod sign_in;
mod speed_test;
#[cfg(test)]
mod tests;
mod title;

use std::io::{self, Write};
use std::process::ExitCode;
use std::sync::Arc;

use bale_core::api::Stop;

use failure::{Done, Failure};
use session::Session;

const USAGE: &str = "\
usage: bale-cli <command>

  capability <server>       what the server's sign-in with a code can do
  pair-test <server>        open a sign-in code, then cancel it
  login <server>            sign in with a code and keep the sign-in (~/.config/bale-cli)
  logout

  profiles                  the account's profiles; * acted last
  home [--json] [--for-you] the rows Bale would show
  detail <id> [library-id]  a title's page, opened from that library
  search <query>            the results and their artwork
  calendar [YYYY-MM-DD] [days] [following|trending|all]
                            those days' releases (a week from today, all) and the art each card gets
  overlays                  the badges on cards that the profile sees
  progress <id> [profile]   where the profile stopped (Bale Test)
  library-collections       how many collections each library shows
  library-containers [pages]
                            how many files there are of each container, video and audio format; at most that many
                            pages of 100 per type
  setting <key> <json-value|clear> [device]
                            change one setting of the profile (Bale Test), or of the profile on this computer
  speed-test [quick|accurate]
                            the console's own speed test, from here; the server isn't told
  play-plan <id> [Bale Test] [options]
                            what the server decides for a play; only ever as Bale Test

  BALE_PROFILE=<name> picks another profile than the one that acted last. progress, speed-test and play-plan don't go by it.

play-plan plans as a Series X on a 1080p SDR display, and stops the play when it is done, also on Ctrl+C:
  --file <file-id>          that file instead of the one Auto takes
  --subtitle <index|-1>     that track, or none
  --start <seconds>
  --av1-max-height <1080|2160>
                            1080: as a build without rav1g
  --hdr10                   an HDR10 display
  --fallback-claims         a console whose decoders couldn't be asked
  --delivery auto|hls|remux
  --reanchor <seconds>      then seek there on the server; up to 16 times
  --inspect-hls             the shape of the HLS playlist
  --url-file <path>         write the original file's address, which carries a grant, for your eyes only
  --save-head <path> <MiB>  copy the original file's first bytes
  --save-range <path> <offset> <bytes>
  --hold <seconds>          keep the play open (0-3600). BALE_STOP_AT=<seconds>: where it stopped
";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let stop = Arc::<Stop>::default();
    let ends = stop.clone();
    if let Err(error) = ctrlc::set_handler(move || ends.stop()) {
        eprintln!("Ctrl+C ends bale-cli at once: {error}");
    }
    match run(&arguments, &stop, &mut io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Said(line)) => {
            eprintln!("{line}");
            ExitCode::FAILURE
        }
        Err(Failure::Misused(why)) => {
            eprintln!("{why}\n\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Usage) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run(arguments: &[&str], stop: &Arc<Stop>, out: &mut impl Write) -> Done {
    // Options are read before the server is asked for anything.
    match *arguments {
        ["capability", server] => sign_in::capability(server, stop, out),
        ["pair-test", server] => sign_in::pair_test(server, stop, out),
        ["login", server] => sign_in::login(server, session::path()?, stop, out),
        ["logout"] => {
            resumed(stop)?.end()?;
            Ok(writeln!(out, "Signed out.")?)
        }
        ["progress", id] => title::progress(&resumed(stop)?, id, session::TEST_PROFILE, out),
        ["progress", id, ref name @ ..] => {
            title::progress(&resumed(stop)?, id, &name.join(" "), out)
        }
        ["setting", key, value] => {
            let change = setting::Change::read(key, value, false)?;
            change.make(&resumed(stop)?, &settings_profile(), out)
        }
        ["setting", key, value, "device"] => {
            let change = setting::Change::read(key, value, true)?;
            change.make(&resumed(stop)?, &settings_profile(), out)
        }
        ["play-plan", id, ref options @ ..] => {
            let options = play_plan::Options::read(options)?;
            play_plan::run(&resumed(stop)?, id, &options, out)
        }
        ["speed-test"] | ["speed-test", "quick"] => speed_test::run(&resumed(stop)?, true, out),
        ["speed-test", "accurate"] => speed_test::run(&resumed(stop)?, false, out),
        ["profiles"] => libraries::profiles(&resumed(stop)?, out),
        ["library-collections"] => libraries::collections(&viewer(stop)?, out),
        ["library-containers", ref pages @ ..] => {
            let pages = libraries::page_limit(pages)?;
            libraries::containers(&viewer(stop)?, pages, out)
        }
        ["overlays"] => pages::overlays(&viewer(stop)?, out),
        ["home", ref options @ ..] => {
            let options = pages::HomeOptions::read(options)?;
            pages::home(&viewer(stop)?, options, out)
        }
        ["search", ref words @ ..] if !words.is_empty() => {
            pages::search(&viewer(stop)?, &words.join(" "), out)
        }
        ["calendar", ref days @ ..] => {
            let days = calendar::Days::read(days, calendar::today()?)?;
            calendar::run(&viewer(stop)?, &days, out)
        }
        ["detail", id] => title::detail(&viewer(stop)?, id, None, out),
        ["detail", id, library] => title::detail(&viewer(stop)?, id, Some(library), out),
        _ => Err(Failure::Usage),
    }
}

fn resumed(stop: &Arc<Stop>) -> Done<Session> {
    Session::resume(session::path()?, stop.clone())
}

/// Signed in as the profile that is wanted.
fn viewer(stop: &Arc<Stop>) -> Done<Session> {
    let session = resumed(stop)?;
    session.act_as_wanted(session::wanted_profile().as_deref())?;
    Ok(session)
}

/// Whose settings are changed.
fn settings_profile() -> String {
    session::wanted_profile().unwrap_or_else(|| session::TEST_PROFILE.to_owned())
}
