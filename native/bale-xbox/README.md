# Bale as a program in Rust

`bale.exe` does what the app in C# (`src/Bale.Xbox`) does around the Rust code: it has the window, the keys and Back, says when
Bale leaves the screen and comes back, gives the player its place, switches the TV's mode and answers Narrator. There is no .NET
and no XAML in it. The app in C# is still the one that ships; this one installs beside it as `Bale.RustTest`, "Bale Rust". It
keeps its own sign-in and settings.

| Where | What |
| --- | --- |
| `src/view.rs`, `window.rs`, `thread.rs` | the start, the window's places from the back to the front, the window's thread |
| `src/host.rs`, `keys.rs`, `failure.rs` | what the pages ask of the window, the keys, the message when nothing can be drawn |
| `src/leaving.rs` | the background, suspending and coming back |
| `src/players.rs`, `player*.rs`, `film_*.rs`, `hdmi.rs` | the players' places, the film's picture and memory, the TV's mode |
| `src/narrator.rs` | what a screen reader finds and hears |
| `native/bale-app/src/program` | the rules behind all of this, with their tests on Linux |
| `native/bale-native/src/program.rs` | what it calls of the library, where the app in C# has the C functions |

A new rule belongs in `bale-app`, with a test; this crate has the calls of Windows.

## Build (on Linux)

It needs what [the test app](../bale-ui-test/README.md) needs (`XWIN_DIR`, `MSIX_TOOLS_DIR`, `uv`, `openssl`), `cargo xwin` with
LLVM's `clang-cl` on the `PATH`, and a finished Bale package, whose libraries, fonts, pictures and licences it takes:

    BALE_PACKAGE=<a Bale .msix> XWIN_DIR=<...> MSIX_TOOLS_DIR=<...> \
      native/bale-xbox/package/build.sh 0.1.0.1 <output folder>

It leaves a signed `.msix` and its `.cer`. Use a new version for every build.

- `--release` builds it without `debug-probes`, as users get it. Take a release build of Bale for `BALE_PACKAGE` then.
- `--as-bale` gives it Bale's own identity: it is installed over Bale, as an update, when its version is higher.

The manifest is made of `src/Bale.Xbox/Package.appxmanifest`. The package needs the C++ runtime
(`Microsoft.VCLibs.140.00`), which is on every console that has had Bale.

## Install

    XBOX_HOST=<console> scripts/deploy-xbox.sh <output folder>

## Log and debug server

`LocalState/bale.log`, as the app in C# has it (native/bale-core/src/app_log.rs): a line for each step of the start, for each time
that the system says something, for whatever fails with its number, and what the player and the pages write. It has no names and no
addresses.

A debug build has the debug server on port 8790 (scripts/bale-debug.sh). The tools that are still written in C# are missing here,
and say so.
