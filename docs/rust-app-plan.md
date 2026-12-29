# Plan: the rest of Bale in Rust, without .NET and XAML

Status: approved by the owner on 2026-12-26. All steps are done (2026-12-29), the Store's certification kit included: it passes but for two expected points (docs/store-readiness.md). Narrator was heard on 2026-12-29: moves inside a page weren't read, which is fixed since 0.2.9032.477 and to be heard again. When a step is done, its row gets the date and the readings. docs/rust-port.md holds what is ported already and the rules every port follows; they apply here too.

## Where Bale stands

About 226,000 lines are Rust: the network, every feed, the players' readers, the graphics work, and the drawing of every page. When
the plan was written, about 88,000 lines were C#:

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
| Showing the film (`SwapChainPanel`) | a composition surface made from the same swap chain | yes, 2026-12-26; in Bale since part 7d |
| HDR and refresh-rate switching | the same Windows calls from Rust | refresh rate yes, 2026-12-26; HDR not yet, our TV has none |
| The system's media buttons | on the Xbox play/pause comes as an ordinary key, in Bale too; the media controls are registered as well | yes, 2026-12-26 |
| Reading a film (`FFmpegInteropX`) | its generated Rust declarations | yes, 2026-12-26 |
| Sign-ins (`PasswordVault`) and settings (`ApplicationData`) | the same Windows calls and the same stored names, so nobody has to sign in again | the calls yes, 2026-12-26; an update over the old version in step 5 |
| `MediaPlayer`, used only when the engine refuses a film | gone (owner, 2026-12-27): no log ever showed it in use. A refused film is a failure like any other, and the server is asked for another version | goes at the start of 7d |

## How it is done

- **Inside the app that ships now, part by part.** Each step ends with Bale working, tested on the Xbox and pushed. A second app
  beside the first would mean two apps to keep up, with nothing to use until the end.
- **One library.** `bale_core.dll` and `bale_ui.dll` became one, `bale_native.dll`, on 2026-12-26, so that a page's Rust code
  reaches its data and its drawing directly. Since the switch (step 9) the crates are part of `bale.exe` itself.
- **A new crate, `bale-app`.** Each page, the player and the shell is a state with one function: an event comes in (a key, an answer,
  a timer), the changes go out (draw this, read that, open that page). No Windows calls in it, so it is tested on Linux.
  They are all in one window (`native/bale-native/src/pages/window`), which has the way between them
  (`native/bale-app/src/navigation`). Until the switch C# kept one small host for it (`PagesWindow`); now that is the
  program (`native/bale-xbox/src/host.rs`): it passes the keys on, does what the window asks for, and opens the player.
  What such a page is, `native/bale-app/src/page.rs` says, and `host.rs` what it and the host tell each other.
- **The outside goes last.** Once every page, the shell and the player are Rust, XAML holds a single element. Then the Rust program
  replaces the C# program in one step.
- **Same look, same behaviour.** A difference found on the way is reported to the owner as a possible correction of the
  spec, not decided in the port.
- **Tests move with the code.** The C# tests stay while their C# exists (gone with step 10). Before a part is deleted, the cases Rust's
  own tests lack are added there.

## Steps

| Step | What | Done when |
|---|---|---|
| 0 (done 2026-12-26) | **Proof**, in the test app only: a film with subtitles through FFmpegInteropX and the engine without XAML; HDR and refresh switching; media buttons; the system's sign-in store | the film runs as smoothly and with as much memory as in Bale. If not, we stop here and talk |
| 1 (done 2026-12-26) | One library, the `bale-app` crate, and the first pages on it: History, Watchlist, Favorites, Collections, Explore all, Library | readings below no worse |
| 2 (done 2026-12-27) | The other browsing pages: Home, Recommended, For You, person pages, Search, Calendar, Requests, title pages | as above, plus the tour |
| 3 (done 2026-12-27) | Settings, Customize Home, profiles, accounts, sign-in; the last six XAML text fields | typing also tested with the on-screen keyboard. Still open: listening to Narrator, and the languages under Risks |
| 4 (done 2026-12-27) | Dialogs, card menus, PIN pad, toasts | readings below no worse; each kind opened, used and left on the Xbox |
| 5 (done 2026-12-27) | Accounts and settings storage, server search, start-up | an update over the old version keeps every sign-in and setting |
| 6a (done 2026-12-27) | The shell's top bar with its menus, what they read, the offline pill, and the back bar of the pushed pages | the bar's pictures are the same as before in every state |
| 6b (done 2026-12-27) | The way between pages, Back, one place in the window for everything Rust draws, and the last things XAML draws: the start screen, a page that couldn't open, errors with Retry | XAML holds one element and the player |
| 6c (done 2026-12-27) | Changing account and profile, signing out; leaving Bale and coming back; asking for Home and the server's fixed facts earlier at the start | nobody has to sign in again; leaving and coming back as before; Home's first picture earlier |
| 7 (done 2026-12-28) | The player, in three parts: the session with the server (start, progress, quality, next episode); opening and showing the film; controls, options, subtitles, statistics | the same films as in step 0, each kind of route, HDR as far as our TV shows it |
| 8 (done 2026-12-28) | The debug server, with the same commands, so the scripts keep working. In two parts: first the log, the listener and the commands that stay in any case; then the tools for films, sound and memory. One-off probes that have answered their question stay in C# and go with it, if the owner agrees | the same answers as before, in both programs |
| 9 (done 2026-12-28, the certification kit 2026-12-29) | **The switch:** the Rust program replaces the C# one; .NET, XAML and their packages leave the build | pages fade as one picture (6b); the full round of Xbox checks, the Store's certification kit, an update from the version before |
| 10 (done 2026-12-29) | Clean-up: the C# code, its tests and tools are gone, building and documents follow. `bale-cli` is Rust too (`native/bale-cli`). Then the C interface of `bale_native` and `bale_core`, which only C# called: 14,000 lines less; `extern "C"` is left only where another library is called (bale_gpu, HuitzilAV, rav1g, FFmpeg, Windows' ICU) | no C# in the repository; the program calls Rust only |

Steps 2, 3 and 4 can be shared between coders once step 1 has set the pattern. Step 7 can start before 3 to 6 are finished; only 9
needs everything.

### Step 7 in parts

The player page is about 9,000 lines of C# in 34 files, held together by one lock (`_lifecycle`): a start, a seek, a change of track or
quality, a recovery and leaving all take it, and some of them keep it across the network. Rust and C# must never share that lock, so it
moves last, in one step, and everything it talks to moves before it. Each part ships on its own.

| Part | What | Why there |
|---|---|---|
| 7a (done 2026-12-27) | The session with the server: start, head start, new plans, progress, stop, the journal, lost and ended sessions | no screen, no film, tested on Linux; the journal must change hands in one step, with the same file |
| 7b (done 2026-12-27) | Subtitles, closed captions, picture subtitles | the most independent group; its drawing is Rust already |
| 7c (done 2026-12-27) | What the viewer sees and presses: controls, options, pills, Up Next, notices, start screen | 78 names are shared inside this group, so it moves as a whole; a key needs its answer at once, so it is a direct call |
| 7d (done 2026-12-28) | Opening and closing the film: FFmpegInteropX, the engine, the swap chain, media controls, memory | opening and closing belong together (nine steps in a fixed order, partly off the UI thread); the test app of step 0 has the frame. HDMI's HDR switch stays C# as long as it can, since our TV can't prove it |
| 7e (done 2026-12-28) | The flows that take the lock, as one state in `bale-app`, tested with a film and a server that are pretended | then nothing of the player is left in C# but its place in the page |

7d began with what goes instead of moving (owner, 2026-12-27): `MediaPlayer` as the way out when the engine refuses a film, and the
debug tools `present-engine`, `idle-test`, `player-backend` and `frame-delivery`. `frame-log` stays: the rav1g project reads its lines.

### Step 9 in parts

What is left of C# once the player is Rust asks Windows something, keeps something, or only serves XAML. The first two kinds move while
the C# app still runs, so that the switch itself is small.

| Part | What | Why there |
|---|---|---|
| 9a (done 2026-12-28) | What this Xbox can decode, show and pass on as sound: the decoder probe, the claims, rav1g's check and warm-up, the tone map's shaders, the display, who this device is | touches nothing of the player's page, so it runs beside 7e |
| 9b (done 2026-12-28) | What the pages still ask C# for: settings kept on this Xbox, the accent, a library's filters, the Xbox's caption style, days and numbers in the viewer's language, QR codes, links, the network and the connection test. Second half, after 7e: the settings that the player shares (audio language, buffering quality, the Xbox's caption style) | each of them goes from Rust to C# and often back to Rust today |
| 9c (done 2026-12-28) | The Rust program, in a test package beside the C# one: the window, keys, Back, leaving and coming back, the on-screen keyboard, Narrator, and the debug server that step 8 left | the frame is proven by the test app (step 0) |
| 9d (done 2026-12-28, the certification kit 2026-12-29) | The switch: the package, the repository's build and CI, every Xbox check once more, an update over the version before. The Store's certification kit ran with the first production builds: 20 of 22 passed, the other two are expected | |

C# that only serves XAML (elements, focus helpers, Narrator's stand-ins, the memory collection around a film) isn't ported: it goes.

## The proof (step 0)

The same clips from the same computer, on the same Xbox, in the test app without XAML and in Bale 0.2.9032.388. Nothing was
dropped and nothing stalled in either.

| Film | App memory without XAML | App memory in Bale |
|---|---|---|
| H.264 1080p, 30 frames a second | 338 MiB | 402 MiB |
| HEVC HDR10 4K, 60 frames a second, tone mapped on the console | 780 to 790 MiB | 868 MiB |
| AV1 4K, 60 frames a second, through rav1g | 921 to 925 MiB | 930 MiB |

- Subtitles, the film and Bale's own player controls lie over each other correctly. Pausing, seeking, ten films in a row, the
  Xbox's Guide over the film, and leaving for Dev Home and coming back all work.
- Closing a film waits for the UI thread, and the system says "suspending" on that same thread: the film has to be closed from
  another one.
- With the `hevcPlayback` capability the Xbox ended the app when it was left for Dev Home, and Bale 388 as well. Without it the app
  came back to its page. Bale survived this a few days earlier, so it is not settled what decides it. Seen again after step 1:
  Bale from a fresh start, without a film, and the 8 MiB test app are ended alike, within seconds, without a crash. Another
  developer's app was suspended all the while and may take the only place. With Edge in front Bale stays suspended and comes back.
  Step 6 looks at it.
- Moving subtitles took 200 MiB of graphics memory after about a minute, in Bale too: the layer left one frame signal behind at every
  pause, so its frames queued up. Fixed the same day.

## What is measured

The same readings (a script on the development computer) before step 1 and after every step, on the same Xbox. A step that is
clearly worse than the one before is fixed before the next begins.

| Reading | Before (0.2.9032.388) | One library (0.2.9032.391) | Step 1 (0.2.9032.393) | Step 2 (0.2.9032.403) | Step 3 (0.2.9032.407) | Steps 4 and 5 (0.2.9032.413) |
|---|---|---|---|---|---|---|
| App memory on Home after a fresh start | 158 MiB after 8 seconds; 211 in an earlier reading, of it .NET's own heap 5, Rust 8; most of the rest is XAML and the system | 147 and 177 MiB after 8 seconds in two starts | 147 to 178 MiB in three readings after two starts | 147 and 149 MiB in two starts | 147 to 178 MiB in five starts; 145 once .NET has collected for the first time | 167 MiB; 139 and 140 in two starts of step 5 alone |
| App memory after a fixed tour (Home, six titles, a film, back) | 187 MiB; 192 before it, 610 in the film | 180 MiB; 178 before it, 634 in the film | 186 MiB; 181 before it, 621 in the film | 198 MiB; 166 before it, 625 in the film (see below) | 197 MiB; 160 before it, 634 in the film | 191 MiB; 162 before it, 605 in the film |
| Opening Home until its first and its last picture | 0.61 s and 0.81 s (27 pictures) | 0.52 and 0.74 s; 0.77 and 0.98 s in another start | 0.82 and 1.03 s, of it 0.74 s the server's answer on a slow line; the page itself needs 0.08 s for the first and 0.29 s for the last picture | 0.57 and 0.77 s, of it 0.48 s the server's answer; the page itself 0.08 and 0.28 s | 0.68 to 0.73 and 0.88 to 0.94 s, of it 0.60 to 0.65 s the server's answer (see below); the page itself 0.08 to 0.10 and 0.28 to 0.29 s | 0.55 and 0.75 s, of it 0.44 s the server's answer; the page itself 0.11 and 0.31 s |
| UI thread's time per key while Right is held on Home | half of the keys under 0.94 ms, at most 6.96 ms | half under 1.02 ms, at most 6.80 ms | half under 1.04 ms, at most 7.09 ms | half under 0.98 ms, at most 6.78 ms | half under 1.05 ms, at most 6.83 ms | half under 1.07 ms, at most 6.44 ms |
| Pressing Play until the picture moves; missed frames in four films | 1.15 to 1.24 s; none | none missed (nothing of the player changed) | none missed | none missed, no stalls | none missed, no stalls | none missed, no stalls |
| Package | 48.8 MiB, of it 11 for the C# program | 48.5 MiB | 48.6 MiB | 47.9 MiB | 47.5 MiB | 47.5 MiB |
| Building a package | about 10 minutes | about 8 minutes | 6 to 8 minutes | 8 minutes | 10 minutes beside other work | 5 to 8 minutes |

Opening and leaving the grid pages 26 times left the memory where it was (168 MiB before, 147 after). The app has
1,500 lines of C# less; what stays is one host of 310 lines for all grid pages, and 220 lines that the next pages share.

After step 2 the tour ends about 30 MiB above its start. It is a level, not a leak: 18 more titles left it at 200 MiB. .NET
collects its memory less often now that less runs in it (9 times in the whole test), and the XAML shells of closed pages wait for
that. They go with XAML.

At step 3 the server took longer to answer Home. It was the same with fresh connections as with open ones, and the server's plain
health answer varied from 0.23 to 0.61 s in the same minutes. To be sure, step 2's code was packaged again and measured in turn with
part 7a's within five minutes, three starts each: 0.58, 0.75 and 0.71 s for step 2's, 0.61, 0.65 and 0.66 s for 7a's, and the same
0.10 and 0.29 s for the page's pictures. So it is the server's hour and not Bale. Readings of the server's answer are therefore only
compared with ones taken in the same minutes.

What Bale could do itself, in steps 5 and 6, where the start and the shell move (done in 6c, readings below):
- Ask for Home at the moment a profile is chosen, not after the shell's page is built (0.26 s later) and the shell's own requests are
  on their way.
- Ask for the server's fixed facts while "Who's watching" is on screen. That works for `settings/contract/capabilities` only: the
  server refuses `home/capabilities` without a profile. Bale keeps its answer for each server instead: the next start asks for the
  rows with it at once, asks for it again beside them, and repeats the rows if the server says something else now.

Part 7a (0.2.9032.408) reads the same: Home at 167 MiB, 0.65 s for the server's answer and 0.09 and 0.29 s for the page's first and last
picture, half the keys under 1.02 ms and at most 6.56, no missed frame and no stall in the four films. The tour ran after an hour of
films and ended where it began (213 MiB before, 634 in the film, 211 after). On the Xbox: resuming, leaving, Bale ended by force in the
middle of a film (the next start closes the session on the server with the right place), seeks and changes of audio and subtitles in
direct files, remuxes and HLS, quality lowered after a stall and restored, three episodes in a row, outages of 30 seconds.

Steps 4 and 5 were tested on the Xbox as an update over part 7a's build and over each other. Every stored setting, saved server and
sign-in was still there, with the same names, types and lengths, and no account had to sign in again. On a public test server:
changing to its account, signing out of it (only its own entries went), adding the server again by typing its address, a refused and
an accepted password. The server search finds a server in the network and drops it once it is silent. Bale left for Edge and brought
back through the Xbox's Guide is the same process with the same page: an open card menu stood there as before, on the same entry,
and a film had closed to its title page with Resume. Leaving for Dev Home still ends Bale (step 6). Not tested: the notice for a
lost network, because the Xbox can only be reached over that network. About 4,400 lines of C# are gone with the two steps.

Part 7b (0.2.9032.415) reads the same again: Home at 140 MiB in two fresh starts, 0.11 and 0.29 s for the page's first and last
picture, half the keys under 1.04 ms and at most 6.45, the tour at 163, 620 and 192 MiB. One of eight films waited 0.14 s for the
network; the other seven missed no frame. Tested on the Xbox: text subtitles with their own and with Bale's style, PGS in direct files
and over HLS, DVD and DVB pictures, closed captions; from the start, after jumps, while paused, past the end of a PGS window; changed in
the running film, several times in a row, off and on; a new colour from Settings; lines rising above the controls; Back at eight moments
of a film's start and in the middle of a change; Edge in front and back. After ten films with subtitles the memory was where it began.

Part 6a (0.2.9032.418) reads the same: Home at 139 to 140 MiB in three fresh starts, 0.08 and 0.28 s for the page's first and last
picture, half the keys under 1.09 ms and at most 6.45, the tour at 159, 606 and 191 MiB, no missed frame and no stall in the four films.
Twenty pictures of the bar, its menus and a title page's Back, taken before and after, differ in at most 50 of 2 million pixels each, and
those by a shade. Tested on the Xbox: every menu and its sections, choosing another library and a part of it, Back through all of them to
"Leave Bale?", History, Settings and back to the avatar, quick moves along the tabs, the offline pill, a toast beside the avatar, the bar
failing and coming back; the chosen library is kept over a restart; Edge in front with a menu open, and the menu stands there as before.
The app has 3,700 lines of C# and XAML less.

Part 7c (0.2.9032.421) reads the same: Home at 139 to 140 MiB in three fresh starts, 0.08 and 0.28 s for the page's first and last
picture, half the keys under 1.02 ms and at most 6.50, the tour at 155, 600 and 191 MiB, no missed frame and no stall in the four films.
A film starts as quickly as before (medians of five: H.264 0.83 s, HEVC 0.89 to 0.99 s). Sixty pictures of the player, taken before and
after with the same keys, differ only in the time of day, live figures and running countdowns. Tested on the Xbox: every control, scrub
and cancel, the triggers tapped and held, the bumpers, A and B of a real controller; every tab of Options; another audio track and other
subtitles, which the title's page shows afterwards; closed captions; Skip Intro and Skip Credits, asked and automatic, credits that run
to the end; the Up Next card counting down, hidden, and with Bale left meanwhile; Bale left while a trigger is held; the pill after
buffering and "Restore quality"; the start screen; an error with Retry; the drawing failing and coming back. The app has 3,700 lines of
C# and XAML less.

Part 6b (0.2.9032.424) needs less memory: Home at 126 to 128 MiB in three fresh starts (139 to 140 before), the tour at 142, 600 and
167 MiB (155, 600 and 191). 0.11 and 0.30 s for the page's first and last picture, half the keys under 1.08 ms and at most 6.57, no missed
frame and no stall in the four films. Opening a title takes 370 to 390 ms until its fade is over, going back to Home 556 to 581, both as
before; the debug log now says it for every page ("the window: ... settled after"). A film starts in 0.93 s (H.264) and 0.92 s (HEVC),
medians of nine, within the spread of 7c's. Ninety-six pictures of all pages, taken before and after with the same keys, differ only in
what the server had changed meanwhile and in titles that run; the error pages and warnings of the last XAML look as before but for the
size of Retry on a page that couldn't open. Tested on the Xbox: keys and Back during fades, quick changes of tabs, Play and Back while the
film still opens, an episode running into the next one, Bale left during a film and in the middle of a fade, pages and the bar failing and
coming back, a new accent colour, fifteen round trips without a leak. The app has 3,600 lines of C# and XAML less.

Part 6c (0.2.9032.427) shows Home in half the time. From the choice of a profile to Home's first picture it takes 0.67 s and to the last
one 0.86 s (medians of eleven starts); the build before took 1.49 and 1.67 s in the same quarter of an hour. Home at 126 to 128 MiB, the tour at
133, 565 and 160 MiB (142, 600 and 167), half the keys under 1.09 ms and at most 7.23, no missed frame and no stall in the four films, a
film's start in 0.86 s. Ninety-six pictures of all pages differ from 6b's only in what the server had changed. In some starts Home's rows
are put in once more after three seconds, without anything moving: the server hands out an old list while it makes a new one, and Home
always read twice. Tested on the Xbox: a start while the server couldn't be reached, and Retry; Bale left for Edge and brought back from
Home and from a film; the Guide over a film; the speed test in Settings, and one that a film ends; quality lowered after a stall. On a
public test server: signing out, adding the server and signing in again, changing the account and going back. Not tested there: a second
profile chosen before the first one's Home is in, a login that the server ends, the reset of a learned limit (all three have tests on
Linux). The app has 6,300 lines of C# and XAML less.

Part 7d (0.2.9032.428) changes nothing that a viewer sees or a script reads. Fourteen kinds of film (H.264, HEVC, AV1 through rav1g and
dav1d, MPEG-2, VP9, HDR10 in HEVC and AV1, software HEVC 4:2:2 and H.264 10-bit, HLS, a remux) were opened, moved to another place,
paused and left on 427 and 428: the player's log and its statistics are the same but for the order of a few lines and three debug lines
that went with their tools. A film starts in 0.82 s (median of fourteen; 0.86 before) and none of the films missed a frame. The player's controls over a paused
film are the same picture to the pixel. After twelve films the app can get as much memory as before the first (3,278 MiB). The tour reads 150, 585
and 173 MiB (142, 601 and 176), half the keys 1.02 ms and at most 8.07. Tested on the Xbox: Back at ten moments of a start, four
skips in a row, sound switched in place, text and picture subtitles, quality lowered after a stall, twelve seconds without a network, a film that
fails twice and Retry, an episode running into the next, the Guide over a film, Bale left for Edge during a film. Not tested
there: Dolby Vision, HDR output (our TV has none), a media remote. The app has 3,900 lines of C# less.

0.2.9032.431 mends what Home's quicker start (6c) had brought: its cards were often drawn before the profile's badges were known, and got
them three seconds later. In eight starts they had them at once, and the last picture came after 0.74 to 0.93 s.

Part 9a (0.2.9032.438) changes nothing that a viewer sees. The Xbox answers the same questions as before: what it decodes, what it tells
a server, its display and sound output, the versions Auto takes. Six kinds of film leave the same log and statistics as on 428, four
films missed no frame, and half the keys take 1 ms. Also tested there: what is made ready once Home rests (a key delays it, leaving Home
ends it, an AV1 title's page makes its own decoder ready), Hardware decoding changed, kept over a restart and changed back, Bale left for
Edge. Not tested there: a display with HDR, a receiver that takes Dolby. The app has 900 lines of C# less.

Its starts showed two older mistakes. Home's rows came 0.35 s later in nine of ten: twelve requests leave when a profile is chosen, only
four connections were open, and which request had to open one was up to chance. They are opened now while Who's watching is on screen: the
bar comes after 0.14 s (0.55 before), the first picture after 0.55 s (0.69), the last after 0.74 to 0.81 s, in five starts of five. And
when nothing at all can be drawn, the window's own "This page couldn't open" with its Retry shows again instead of a black screen.

The first half of 9b (0.2.9032.446) changes nothing that a viewer sees either. Numbers, times and days are written by Windows' own rules for
the viewer's region, asked in Rust: a comparison on the Xbox with what .NET writes, over 889 languages and 144 time zones, found no
difference. The settings kept on this Xbox are read where the C# app left them. Also tested there: the Calendar's days and filter, an accent
changed in Settings, the Xbox's caption style, a library's order over a restart, the QR codes and Open in Edge, leaving Bale, the connection
test, and signing out and in again on the public demo server. Home starts as before (bar 0.18 s, first picture 0.38 to 0.67 s, whichever
version runs). About one start in seven still gets its bar 0.4 s later: an answer of the server that takes three times as long as the
others, on a connection that was open. Asking on every connection twice beforehand didn't rule it out, so it was left out again. The app has
1,100 lines of C# less.

Part 7e (0.2.9032.448) changes nothing that a viewer sees. Who may do what when in the player is one state in Rust, without a lock, tested
on Linux with a pretended film and server; the page in C# keeps its elements, the keys, HDMI's switch and .NET's memory. New is what happens
when the player's own code fails: the film closes and the viewer is back on the page before, where the app used to end. On the Xbox no film
started at first: the mark "a step is under way" was lost as soon as something happened during a step, so the page's first answer came into the
middle of the step that had asked. Linux's tests couldn't see it; the mark is one shared, tested type now (`busy.rs`), for the window too.
After that, 14 kinds of films log what they logged before, line by line. Tried as well: skips in a row, near the end and with a change of
sound between them (direct, remux, HLS), subtitles chosen with a skip during the load, a film that fails twice and its Retry, the quality
lowered and restored, an outage of 20 s, a remux paused for 72 s, a skip that never lands, an episode into the next, Back at ten moments of a
start and during Up Next, leaving Bale during a start, a film, the error and the next episode, another account after a film. Readings: an H.264
film opens after 787 ms (median of nine; 816 before), an AV1 film after 745 ms; four films without a missed frame or a stall; the tour 148 →
565 → 159 MiB (150 → 585 → 173 on 0.2.9032.428); after twelve films the app still gets as much memory as after six. Not tried: HDR output,
Dolby Vision and a receiver. The app has 10,400 lines of C# less.

The second half of 9b (0.2.9032.450) moved the last three settings that the player shares and the connection's debug text. It found one
mistake of 7e: a film started before the first read of the settings (a moment after signing in) didn't know the remembered buffering
quality. On the Xbox: the buffering quality changed, kept over a restart and used by the next film, "Use Xbox caption settings" on and off
(this Xbox leaves every caption setting at its default, so Bale's own look stays, as intended), subtitles chosen and turned off in the
player, the speed test, leaving Bale for Edge. Readings: the bar after 0.14 to 0.17 s in four starts of six (0.47 in the other two), the last
picture after 0.78 to 0.82 s; the tour 132 → 575 → 159 MiB; four films without a missed frame or a stall. The app has 400 lines of C# less.

The first part of 8 (0.2.9032.454) moved the app's log, the debug server's listener and all commands that stay in any case. Its answers on
Home, a title page and in a film are those of 0.2.9032.450, apart from what was meant to change: `tree` and `goto`, which walked through
XAML, are gone, `where` names what lies over the page, and a window that is busy says so after 4 s. Two `open` at once give one page and
one refusal. Pages, dialogs and the player were made to fail and showed their messages. Bale left for Edge and brought back answers again.
An outage of 20 s in a film passed without a stall. Found on the way: a search field lost the focus's name when its results came, which
Narrator would have noticed in the Rust program; fixed, with a test. The app has 3,600 lines of C# less.

The second part of 8 (0.2.9032.463 and 464) moved the tools for films, sound and memory: what the Xbox can do, statistics and their hidden
rows, late pictures, recordings of the sound, the tone map's bench, memory pressure and the memory probe, the CPU by thread, subtitles by
hand, the refresh rate. On Home and in a film they answer what 0.2.9032.449 did, except for what only .NET knew. The probes that stay in C#
share one gate with Rust's: the second of two at once is refused. Readings: four films without a missed frame or a stall; the tour 172 →
600 → 187 MiB; 1.0 ms for a key on Home. The app has 6,700 lines of C# less; 15,700 are left, most of them declarations, records and XAML's
helpers that go with the switch.

The Rust program (9c, test package 0.1.10.1, 2026-12-28) starts, shows every page and plays films on the Xbox without .NET and XAML in the
package. Tried with a controller: typing on the on-screen keyboard, one step for each press of Back, "Leave Bale?", the menus, a tone mapped
HDR film with the controls, the shelf and skipping, the next episode by itself, a film that fails (the server's version, then the error and
Retry), leaving for another app during a film and coming back to its title page. The controls go away while a film is paused; the C# app
does the same. It uses 62 to 97 MiB on Home. Its package is built from the repository alone, with its own checks, and every test that only
.NET had is in Rust.

Its later packages (0.1.10.3 and 0.1.10.5) show ten clips with subtitles, HDR and captions pixel for pixel as the C# app does, films of every
shape in their place, and change the TV's refresh rate and back. After 38 films in a row neither its memory nor its handles have grown. As
an update over the C# app (0.2.9032.465 over 464) it kept both servers and all three accounts. On the same server, the same evening:

| Reading | C# (0.2.9032.463) | Rust (0.2.9032.465) |
|---|---|---|
| App memory: Home, in the film, Home again | 172 → 600 → 187 MiB | 120 → 556 → 133 MiB |
| From the launch to the first page, asked over the network | 0.74 s (0.2.9032.466) | 0.57 s (0.2.9032.468) |
| A key on Home | 1.0 ms | 1.0 ms |
| Four films | nothing missed, no stall | nothing missed, no stall |
| The bar after a profile is chosen; Home's last picture | 0.16 to 0.54 s; 0.59 to 1.25 s (0.2.9032.462) | 0.15 to 0.49 s; 0.75 to 1.14 s |

A walk through 82 views of the pages gave the same pictures from both, but for what had changed on the server meanwhile, the running
titles and the text cursor. 18 kinds of films log the same, line by line, but for the two lines that describe the window. Narrator can only
be turned on with a controller in hand; `navlog` says what it is told, also while it is off.

In the C# app a page doesn't fade as one picture: for a moment its backdrop shows a hard left edge, as composition inside XAML's window
fades each part on its own. In the Rust program it does (seen in pictures from the middle of a fade, 2026-12-28).

The switch (9d, 0.2.9032.470, 2026-12-28): `build.sh` makes every package, with Bale's own identity (`--as-bale`), for users (`--release`)
and for the Store (the reserved identity from the environment), and refuses one that breaks a rule. CI runs the same script on Linux and
then Microsoft's certification kit on Windows. `scripts/setup-xbox-tools.sh` installs the pinned tools for both CI and a new machine; it ran
in an empty Ubuntu 26.04, not yet on GitHub. The packages no longer say where they were built. The scripts of the C# app's package are gone,
so that app can't be packaged any more. On the Xbox, as an update over 0.2.9032.469, it kept the sign-ins and the profile. Readings: the
tour 131 → 549 → 127 MiB, four films without a missed frame or a stall, 1.0 ms for a key on Home. A walk through
90 views of the pages gave the pictures of 0.2.9032.465, but for what had changed on the server meanwhile.

The clean-up (step 10, 0.2.9032.475, 2026-12-29): the release `bale.exe` is 150 KB smaller and `bale_gpu.dll` lost 14 functions that nobody
called. Readings: 1.0 ms for a key on Home, four films without a missed frame or a stall, the first page 0.43 s after the launch, asked on
the Xbox itself. The player's log is the one of 0.2.9032.474 for pause, skips, another sound track, Back while a film loads, the next episode
and leaving for another app. A walk through 97 views gave the pictures of 0.2.9032.474, but for what had changed on the server and for the
new wording of "Skip intros".

What to expect: less memory in the menus, no more pauses from .NET's memory collection, a quicker start, a smaller package, much quicker
builds, and one language. The test app used 68 to 80 MiB where Bale's Home used 211 to 235 (2026-12-11), but it had no server, no
pictures from the network and fewer features, so the real gain will be smaller. Nothing changes in what a viewer sees.

## Risks

- **HDR and Dolby Vision** can only be checked as far as our own TV shows them; the rest is read from what the Xbox reports.
- **Typing Chinese, Japanese and Korean** needs its own test, with another keyboard language on the Xbox. Not done in step 3; before 9.
- **An update must not lose sign-ins**: same package, same stored names, tested with an update over the old version in 5 and 9.
- **New features meanwhile** are written in Rust, and not in the part that is just being moved. Live TV waits for step 10 (owner
  2026-12-26).
