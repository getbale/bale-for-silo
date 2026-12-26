# Plan: the rest of Bale in Rust, without .NET and XAML

Status: **proposal of 2026-12-26, waiting for the owner.** No code moves before that. When a step is done, its row gets the
date and the readings. docs/rust-port.md holds what is ported already and the rules every port follows; they apply here too.

## Where Bale stands

About 226,000 lines are Rust: the network, every feed, the players' readers, the graphics work, and the drawing of every page. About
88,000 lines are C#:

| Part | Lines | What happens to it |
|---|---|---|
| Declarations of the Rust functions (`Bale.Core/Native`) | 6,900 | goes by itself |
| Code that hands pages to the Rust UI (`RustUi.cs`, `RustPanel.cs`, ...) | 3,700 | goes by itself |
| `Bale.Core` classes that call Rust | 14,500 | mostly wrappers and records: go with their last caller |
| `Bale.Core` in plain C# | 8,700 | ported with the page or player part that uses it |
| Pages, dialogs, menus, the top bar | 19,600 | ported: what a page loads, remembers and does on a key |
| Player | 11,800 | ported |
| Services: accounts, settings, navigation, artwork | 7,300 | ported; close to half only serves XAML and goes |
| Debug tools | 15,500 | sorted: what the scripts use is ported, finished one-off probes go (list to the owner first) |

So roughly 45,000 lines have to be rewritten, and part of the debug tools.

## What .NET and XAML still do, and what takes over

| Today | In Rust | Proven on the Xbox? |
|---|---|---|
| The window, keys, suspend and resume | `CoreApplication` and `CoreWindow`, as in native/bale-ui-test | yes, 2026-12-11 |
| Hosting the drawn pages | the same system compositor, without a XAML element around it | yes, 2026-12-11 |
| Text fields and the on-screen keyboard | `CoreTextEditContext` (native/bale-ui `entry.rs`) | yes for typing and the keyboard; input methods for Chinese, Japanese and Korean not yet |
| Narrator | our own UI Automation provider (`narrator.rs`) | partly |
| Showing the film (`SwapChainPanel`) | a composition surface made from the same swap chain | **no: step 0** |
| HDR and refresh-rate switching, the system's media buttons | the same Windows calls from Rust | **no: step 0** |
| Reading a film (`FFmpegInteropX`) | its generated Rust declarations exist | declarations only |
| Sign-ins (`PasswordVault`) and settings (`ApplicationData`) | the same Windows calls and the same stored names, so nobody has to sign in again | no |
| `MediaPlayer`, used only when the engine refuses a film | the same Windows class from Rust, or gone if the logs show it isn't needed | decided in step 7 |

## How it is done

- **Inside the app that ships now, part by part.** Each step ends with Bale working, tested on the Xbox and pushed. A second app
  beside the first would mean two apps to keep up, with nothing to use until the end.
- **One library.** `bale_core.dll` and `bale_ui.dll` become one, so that a page's Rust code reaches its data and its drawing
  directly.
- **A new crate, `bale-app`.** Each page, the player and the shell is a state with one function: an event comes in (a key, an answer,
  a timer), the changes go out (draw this, read that, open that page). No Windows calls in it, so it is tested on Linux.
  C# keeps one small host per page: it passes the keys on and opens what Rust asks for.
- **The outside goes last.** Once every page, the shell and the player are Rust, XAML holds a single element. Then the Rust program
  replaces the C# program in one step.
- **Same look, same behaviour.** A difference found on the way is reported to the owner as a possible correction of the
  spec, not decided in the port.
- **Tests move with the code.** The C# tests stay while their C# exists. Before a part is deleted, the cases Rust's own tests lack are
  added there.

## Steps

| Step | What | Done when |
|---|---|---|
| 0 | **Proof**, in the test app only: a film with subtitles through FFmpegInteropX and the engine without XAML; HDR and refresh switching; media buttons; the system's sign-in store | the film runs as smoothly and with as much memory as in Bale. If not, we stop here and talk |
| 1 | One library, the `bale-app` crate, and the first pages on it: History, Watchlist, Favorites, Collections, Explore all, Library | readings below no worse |
| 2 | The other browsing pages: Home, Recommended, For You, person pages, Search, Calendar, Requests, title pages | as above, plus the tour |
| 3 | Settings, Customize Home, profiles, accounts, sign-in; the last six XAML text fields | typing also tested with the on-screen keyboard and Narrator |
| 4 | Dialogs, card menus, PIN pad, toasts | |
| 5 | Accounts and settings storage, server search, start-up | an update over the old version keeps every sign-in and setting |
| 6 | The shell: top bar, navigation, Back, suspend and resume | XAML holds one page and the player |
| 7 | The player, in three parts: the session with the server (start, progress, quality, next episode); opening and showing the film; controls, options, subtitles, statistics | the same films as in step 0, each kind of route, HDR as far as our TV shows it |
| 8 | The debug server, with the same commands, so the scripts keep working | |
| 9 | **The switch:** the Rust program replaces the C# one; .NET, XAML and their packages leave the build | the full round of Xbox checks, the Store's certification kit, an update from the version before |
| 10 | Clean-up: the C# code and its tests go, `bale-cli` becomes Rust, building and documents follow | no C# in the repository |

Steps 2, 3 and 4 can be shared between coders once step 1 has set the pattern. Step 7 can start before 3 to 6 are finished; only 9
needs everything.

## What is measured

The same readings before step 1 and after every step, on the same Xbox. A step that is clearly worse than the one before is
fixed before the next begins.

| Reading | Today (0.2.9032.388) |
|---|---|
| App memory on Home after a fresh start | 211 MiB, of it .NET's own heap 5, Rust 8; most of the rest is XAML and the system |
| App memory after a fixed tour (Home, six titles, a film, back) | taken in step 0 |
| Start until Home's rows and pictures show | taken in step 0 |
| Time per key and between frames' commits while Right is held on Home | taken in step 0 |
| Pressing Play until the first picture; missed frames in four films | taken in step 0 |
| Package | 48.8 MiB, of it 11 for the C# program |
| Building a package | about 10 minutes |

What to expect: less memory in the menus, no more pauses from .NET's memory collection, a quicker start, a smaller package, much quicker
builds, and one language. The test app used 68 to 80 MiB where Bale's Home used 211 to 235 (2026-12-11), but it had no server, no
pictures from the network and fewer features, so the real gain will be smaller. Nothing changes in what a viewer sees.

## Risks

- **Showing the film without XAML** is the one part never tried, so it comes first.
- **HDR and Dolby Vision** can only be checked as far as our own TV shows them; the rest is read from what the Xbox reports.
- **Typing Chinese, Japanese and Korean** needs its own test in step 3.
- **An update must not lose sign-ins**: same package, same stored names, tested with an update over the old version in 5 and 9.
- **New features meanwhile** are written in Rust, and not in the part that is just being moved. Live TV waits for step 10 (owner
  2026-12-26).
