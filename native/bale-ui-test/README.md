# Bale UI test app

One question: can Bale's UI be plain Rust, without XAML or .NET? This app draws a Home-like page (top bar, hero, six
rails of 20 cards) with [`bale-ui`](../bale-ui): Windows.UI.Composition visuals, DirectWrite text and WIC pictures in
a CoreWindow. It has no server and no account: titles are invented and pictures are generated at build time. It
installs beside Bale as `Bale.UiTest`.

## Build (on Linux)

Needs Rust with the `x86_64-pc-windows-msvc` target, `uv`, `openssl`, the Windows SDK and CRT libraries splatted by
`xwin` (`XWIN_DIR`, the folder with `crt/` and `sdk/`), and `makemsix` and `osslsigncode` (`MSIX_TOOLS_DIR`, the
folder with `msix-build/` and `osslsigncode-build/`). The linker is the one in rustup's toolchain.

    XWIN_DIR=<...> MSIX_TOOLS_DIR=<...> native/bale-ui-test/build.sh 0.1.0.1 <output folder>

For playing films, `BALE_PACKAGE=<a Bale .msix>` adds Bale's own libraries (reader, FFmpegInteropX, FFmpeg, engine).

It leaves a signed `.msix` and its `.cer`. Use a new version for every build: reinstalling a version can drop the
app's inbound networking.

Checks: `cargo nextest run` in `../bale-ui` (Linux), and in both crates `cargo clippy --all-targets -- -D warnings`
with and without `--target x86_64-pc-windows-msvc` (here also with `--all-features`).

## Install

    XBOX_HOST=<console> scripts/deploy-xbox.sh <output folder>

The script takes any package folder; its messages say "Bale" for this one too.

## Keys

Arrows, D-pad or left stick move; Enter or A presses the card in; Escape or B goes to the first card. Up from the
first row reaches the top bar, where Enter or A on Search opens the Search page. Its two fields take typing from a USB
keyboard at once; Enter or A shows the on-screen keyboard, whose done key submits (see `/log`). Escape or B closes the
keyboard, then the page. A held direction moves every 250 ms.

## Debug server

Port 8792, only in builds with the `debug-server` feature (`build.sh` turns it on). No sign-in: trusted networks only.

| Request | Answer |
| --- | --- |
| `/where` | focus, scroll targets (epx), realised rows and cards, pictures still loading |
| `/key?name=up` | one press (`up`, `down`, `left`, `right`, `enter`, `escape`), then as `/where` |
| `/hold?name=right&ms=3000` | a press held for `ms`, with the system's repeats; answers after it as `/where` |
| `/smooth?name=right&ms=4000` | a hold, with how long the UI thread kept urgent work waiting and the time between its commits (p50, p95, max) |
| `/text?value=abc` | types percent-encoded text into the focused field, then as `/where` |
| `/uia` | the page as Narrator gets it, read through the app's own UI Automation provider |
| `/mem` | app memory and limit (MemoryManager), GPU usage and budget (DXGI), drawing surfaces |
| `/stats` | startup milliseconds since the process began, UI-thread milliseconds per key, surfaces |
| `/rebuild` | draws everything on a new graphics device, as after a lost one |
| `/log` | the log, also in `LocalState/bale-ui-test.log` |
| `/film?url=...` | plays a film (see below) and answers with its first state |
| `/film-state`, `/film-mark` | position, first picture, decoded and dropped frames and stalls since the last mark, the subtitle layer's drawing times; a new mark |
| `/film-play`, `/film-pause`, `/film-seek?to=60`, `/film-close` | |
| `/system-display` | the screen's current mode and those it offers |
| `/system-display-to?hz=50&hdr=1` | switches the refresh rate, and to HDR where the screen has it; without `hz`, back to the start |
| `/system-key?vk=179` | sends a key as the system does, here play/pause |
| `/system-vault` | writes, reads and removes a sign-in in the system's store |

`startup_ms` counts from the moment the system created the process (`process_created_unix_ms`), which is after the
launch button. `main` is the app's first code; `page_built` the visuals and texts made; `first_commit` the compositor
having taken them; `pictures_uploaded` and `all_visible_pictures` the same two steps for the focused row's pictures
and the backdrop. `/smooth` asks for commits back to back, so the interval's best case is one display frame. Neither
of its numbers is a frame time: animations run in the system compositor, which an app cannot time. A key's time is what the UI
thread spends on it; the animations run in the system compositor. `surface_bytes` is width x height x 4, without the
texture space the system adds.

## Playing a film

Step 0 of [the plan for the rest of the Rust port](../../docs/rust-app-plan.md): the film lies under the page, as a
composition surface made from the engine's swap chain, with no XAML. `/film` takes the settings Bale chooses for a film
by hand (`native/bale-core/src/film_opening`): `opt=name:value` for the wrapper's options (several times), `decoder=`, `buffer=`, `start=`,
`sub=1` for made-up subtitles of which every other line moves, `controls=1` for Bale's player controls on top. The film
has to be on a server that answers byte ranges, also those counted from the end.

## What is kept in memory

- **Rows**: the one above the focused row to two below it.
- **Cards**: those in the slots (8 posters or 4 landscape cards) and two more on each side.
- Pictures are decoded on two threads at their drawn size. Rows and cards left behind go when the scroll ends.
- Card corners use one `CompositionGeometricClip` per card size, shared by all cards. A mask brush would need a mask
  surface and a second texture read per card.
- The rails' side fade is a real mask: each margin shows a `CompositionVisualSurface` of the rows through a small
  gradient. That is an offscreen picture of the two margins only (about 0.35 MB each at 1080p), not of whole rows.

## Not like Bale

No card menus, rating boxes or caption scrolling; the top bar's tabs don't expand into labels; the hold pace is fixed.
