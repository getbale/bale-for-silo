<!-- Moved verbatim from AGENTS.md on 2026-12-03. -->

# Console scripts and debug tools

The scripts find the console themselves: `XBOX_HOST` if set, else the first of `XBOX.lan`, `XBOX.local`, `XBOX`,
`xbox.home.arpa` whose Device Portal answers (`scripts/xbox-host.sh`; `XBOX_HOST_CANDIDATES` overrides the list).
A name the router keeps up to date beats a fixed IP, since the console's address is often a dynamic lease:

```sh
./scripts/deploy-xbox.sh        # install the CI build of HEAD (waits for CI) and launch it
./scripts/xbox-signin.sh        # sign the console user back in after a restart/dev-mode update (deploy runs it; launch 400 = signed out)
./scripts/export-logo.sh        # regenerate the package logo PNGs from assets/logo/*.svg (needs resvg; PNGs are committed)
./scripts/bale-debug.sh log     # follow the live log
./scripts/bale-debug.sh press down down a     # real gamepad input: up down left right a b menu view lb rb lt rt
./scripts/bale-debug.sh key escape            # real keystrokes
./scripts/bale-debug.sh type dune             # typed text
./scripts/bale-debug.sh focus                 # what has focus, and its text
./scripts/bale-debug.sh where                 # page, overlays, focus, status and on-screen controls
./scripts/bale-debug.sh alive                 # running / hung / stopped (+ newest crash dump) via Device Portal; failed or long requests say the same
./scripts/bale-debug.sh home                  # fresh Browse/Home for the current profile; clear Back/Forward history; never pick a profile
./scripts/bale-debug.sh open <content-id> [file=<fileId>]  # wait for Detail, select the exact version, focus Play
./scripts/bale-debug.sh play <content-id> [file=<fileId>] [start=<seconds>]  # normal Play path; wait for player state + plan delivery
./scripts/bale-debug.sh play-url <url> [start=<seconds>]  # debug HTTP file through the real player; no Silo session
./scripts/bale-debug.sh network-limits on   # the server's speed limits apply again; off from the first `play` until restart, so it forces no transcode
./scripts/bale-debug.sh media-fault outage=40  # simulated server outage for every Rust media request/read (0 ends); no args = recovery counters
./scripts/bale-debug.sh media-fault hang=40    # the same requests and reads get no answer, each failing after 30 s (0 ends)
./scripts/bale-debug.sh media-fault empty-tail=3  # next HLS mount: the playlist's last 3 segments hold no media (server 4bee8f8)
python3 -I scripts/serve-media.py ./test-clips --port 8765  # read-only HTTP ranges; see --help for bind/firewall
./scripts/bale-debug.sh play                  # no id: resume the active player after a paused seek
./scripts/bale-debug.sh navlog [N]            # last 1–200 page/input/player events, default 50
./scripts/bale-debug.sh wait page Detail      # wait up to 8 s, then print where (also loaded / text / focus)
./scripts/bale-debug.sh wait --timeout 12000 text "Clear filters"  # 0–15000 ms; HTTP 408 keeps the where body
./scripts/bale-debug.sh storage               # what is stored on this device: names or name patterns, types, lengths, vault entries per resource, files; never a value
./scripts/bale-debug.sh caps                  # installed decoders, display modes, audio mix and baseline
./scripts/bale-debug.sh caps gpu              # D3D11 decode; D3D12 app-mode adapters/compute, game mode and console model
./scripts/bale-debug.sh audio-probe           # IEC 61937 bitstream/PCM formats the audio endpoint takes in exclusive mode now (IsFormatSupported only; docs/audio-passthrough.md)
./scripts/bale-debug.sh audio-tap effect on    # POST tap point: every following engine open inserts bale_gpu's pass-through audio effect (start playback after this)
./scripts/bale-debug.sh audio-tap post 10 out/tap  # record 10 s (1-30) of decoded PCM at pre (wrapper -> Media Foundation) or post (before the renderer): out/tap.wav + out/tap.json event log
./scripts/bale-debug.sh audio-out-test 5 440 channels=8  # bale_gpu exclusive-mode output (offload fallbacks): tone on front L/R, 2/6/8 ch 24-in-32, drift, underruns, sync; uisounds=off; 409 during playback (docs/audio-passthrough.md)
./scripts/bale-debug.sh audio-out-test variants  # Initialize variants (offload first, flags/timing, properties, formats, AC-3/E-AC-3): fresh client per row, never started
./scripts/bale-debug.sh playtest "https://example.org/public.mp4" 3  # muted built-in-player probe; 1–10 s (default 3)
timeout 300 ./scripts/bale-debug.sh playtest suite 3  # Chromium codec samples, sequential; needs a larger outer timeout
./scripts/bale-debug.sh playtest-ffmpeg @/tmp/x 30 software  # debug FFmpegInteropX; URL, @file or suite; 1–60 s; auto|software|system
./scripts/bale-debug.sh playtest-ffmpeg @/tmp/x 30 software threads=4 10bit=off rate=0.75 ahead=8 delay=1 prio=1  # debug-only tuning, no rebuild
./scripts/bale-debug.sh ffmpeg policy        # next real-player attempt; policy (default)|off; HLS unchanged
./scripts/bale-debug.sh suboverlay load "https://example.org/x.ass" [font-url...]  # own subtitle renderer over the open player (.srt/.vtt by extension, else ASS); also clear, stats (default)
./scripts/bale-debug.sh goto "Unwatched#2"     # setup only: focus the second matching control
./scripts/bale-debug.sh rust-home             # the Home page drawn by native/bale-ui inside a XAML page (RustHomePage), invented content; B or `rust-home close` goes back
./scripts/bale-debug.sh rust-home stats       # bale-ui's measurements (JSON) + Bale's app memory and handles; open/close it repeatedly to look for leaks
./scripts/bale-debug.sh rust-grid [stats]     # every grid page is RustAppPage (drawn by native/bale-ui; a failed open shows the error state, see rust-pages): History, Watchlist and Favorites (profile menu and For You's saved lists, with Sort/Filter pills whose panels stay XAML), Explore all, a Collection, a library's Collections (shelves) and a library's Browse (A–Z column drawn by Rust); stats: the open page's JSON (kind "grid": cards, pictures held, GPU memory) + app memory and handles; open/leave a grid page repeatedly to look for leaks
./scripts/bale-debug.sh artwork-loads [clear] # native cache hits, misses, joins and download counts, failures, KB, span and median time by page; clear empties the cache and resets measurements before a cold run
./scripts/bale-debug.sh ui-delay 10           # how long the UI thread keeps a call waiting (one every 10 ms): run it alone, then beside the work in question
./scripts/bale-debug.sh rust-landing [stats]  # Home, a library's Recommended and For You are pages of native/bale-app (`landing_page.rs`) in RustAppPage; `where` says the page's state, rows, cards and focus: the open page's JSON (kind "landing": rows, hero, pictures and backdrops held, GPU memory) + app memory and handles
./scripts/bale-debug.sh rust-search [stats]   # Search is a page of native/bale-app in RustAppPage (a failed open shows the error state, see rust-pages): the open page's JSON + app memory and handles; `rust-ui trueline` exports it
./scripts/bale-debug.sh rust-player fail-on   # close the player layer and fail opens until cleared (ST-6b)
./scripts/bale-debug.sh rust-player fail-off  # the next request retries, without changing playback
./scripts/bale-debug.sh rust-player [stats]  # forced failure status + the open page's JSON (visible, focus_name) + app memory and handles
./scripts/bale-debug.sh rust-calendar [stats]  # the Calendar is drawn by native/bale-ui only: header (month button, filter, day strip sliding one day per move), the selected day (release cards with their art, loading tiles, empty day, error with Retry) and the month picker over the shell; the filter menu is the shared menu (the XAML page was deleted; a failed open shows the error state, see rust-pages): the open page's JSON (focus: month, filter, strip or grid; focus_card, focus_name, day_state, day_cards, cards_made, pictures_shown) + app memory and handles
./scripts/bale-debug.sh rust-home-sections [stats]  # Customize Home (Settings › Appearance › Home sections) is a page of native/bale-app (`home_sections_page.rs`) in RustAppPage, drawn by native/bale-ui: title, the Add row / Options / Done pills, the row cards (grip, name, Server/Yours tag, count, thumbnails, eye; hidden rows dimmed under HIDDEN (N); a grabbed row's up/down chevron), the message and the hint line (the XAML page was deleted; a failed open shows the error state, see rust-pages); the row options and Add row panels (the shared menu) and the reset prompt sit over it: the open page's JSON (mode, focus pill/row, focus_index, focus_name, grabbed, rows, visible_rows, thumbnails_shown, scroll_epx) + app memory and handles
./scripts/bale-debug.sh rust-requests [stats]  # the Requests page is drawn by native/bale-ui only (the XAML page was deleted; a failed open of Requests or Request Detail shows the error state, see rust-pages): the marquee (title, facts, overview, status, stage track), the rows of request posters (badge, title, status or year; the focused row pinned at the band's top), the loading skeleton, the empty page and the error with Retry; what it reads, asks, sends and says is `native/bale-app`'s (`requests_page.rs`: a short Select opens, a held one or Menu asks), and the layer over the pages (`native/bale-app/src/overlays`) shows its toasts and its questions; `where` says its state, rows, cards, focus and open question; Request Detail opened from it is the Rust Detail page with the request parts (ui-pages B.2 item 11, PM-Req); stats: the open page's JSON (state, rows, focus_row, focus_card, focus_name, cards_made, pictures_shown) + app memory and handles; on Request Detail (drawn as the Rust Detail page, ui-pages B.2 item 11; `request_title_page.rs` in `native/bale-app`) also a "Request detail:" line, which `where` prints too: state, primary and second action (kind, label, status icon), focus, submitting/cancelling/following, rail cards and the shown alert
./scripts/bale-debug.sh show requests sample  # the Requests page with built-in rows on any server (also without Requests): no feed read, Select on a card and the Cancel/Remove dialogs only show "Sample page: nothing was sent"; refused while a Requests page is open
./scripts/bale-debug.sh rust-dialogs [stats]  # every dialog (Sign out, Leave Bale?, the other confirmations, the synopsis/biography/request readers, the About link dialog with its QR code; the PIN pad with its profile picture — `show profile pin` opens it over the disposable fixture household, primary PIN 1234, without touching a real profile) is kept by the layer over the pages (`native/bale-app/src/overlays`: what it says, its buttons, Back on release, whom it answers) and drawn by native/bale-ui (no switch, no XAML fallback); `OverlayLayer.cs` holds the focus and passes the keys; stats: forced failure, the last open failure and the open dialog's JSON (buttons, focus_index, focus_name, title, message, card_epx)
./scripts/bale-debug.sh rust-dialogs fail-on   # every dialog open fails: the dialog takes its safe answer at once as Back would (Cancel, Stay, Close), nothing destructive happens, the "This couldn't open" toast shows and the failure is logged (behavior-spec ST-6a)
./scripts/bale-debug.sh rust-dialogs fail-off  # dialogs open normally again (the next opening tries again)
./scripts/bale-debug.sh rust-pages [stats|fail-on|fail-off]  # the Rust pages' open failure (behavior-spec ST-6): `fail-on` makes every open of Search, a person's page, a grid page, a landing (Home, For You, a library's Recommended), Who's watching, Choose a picture, New/Edit profile, the sign-in pages, Settings, Settings › Accounts, Change account, Customize Home, Requests, Request detail, the Calendar and Detail fail until `fail-off`, as a real failure would (one line in the log per attempt, kept as the last open failure); the page then shows the error state in plain XAML, "This page couldn't open" with Retry focused, which opens the Rust page again in place (so it fails again while fail-on is set); Back works as usual; not kept across starts; prints whether forced failure is on and the last open failure
./scripts/bale-debug.sh rust-shell [stats|fail-on|fail-off]  # the shell's top bar (wordmark, tabs, avatar with its picture or initial) and its Library, For You and profile menus drawn by native/bale-ui, the menus from models ShellPage sends (Rust lays them out, keeps the library list's scroll, draws the shadows and runs the Library/For You 120 ms open/close in composition; the profile menu shows and hides at once, as XAML's); menus hang from the Rust bar's tab positions; keys and focus run in bale_core's shell model (focus sits on one invisible host, `RustShellFocus`; navlog `key shell …` and `focus shell …` lines trace it; the debug `focus=` reads `rust shell <focus>`); always on (no switch) and, since step 4b-2, the only bar: there is no XAML bar or menus; places come from the layout tokens, rows, labels (also Narrator's names on `RustShellFocus`) and actions from ShellPage's menu data; if the bar fails to open there is no bar (one error in the log per attempt; stats then say `down` with the last open failure), Back still navigates, and the next page or app resume tries again; `fail-on` closes the bar as failed and makes every open fail until `fail-off` (which opens it again at once), to check that path; it prints whether the bar is up (`rust`) or `down`, the bar's size and scale, tab count and focused tab, the keys (`rust shell <focus> menu=<menu>`, or `none (no bar)`), the profile menu's rows, focused row and label line, and the cascade Rust draws with its rows, focused column and row and measured lines
./scripts/bale-debug.sh rust-profile-editor [stats]  # New/Edit profile and Choose a picture are pages of native/bale-app in RustAppPage (the name is a field of the system's text services, without a XAML text box): title, field, rows, Save/Delete, the card, the description, the choice panels and the loading skeleton; Rust keeps the focused control above the on-screen keyboard; a failed open shows the error state (see rust-pages); the PIN pad and delete dialog stay XAML. Stats: the open page's JSON (focus_name) + app memory and handles
./scripts/bale-debug.sh rust-signin [stats]   # the sign-in pages are always drawn by native/bale-ui (their XAML was deleted; the fields type through invisible text boxes): the server page with Advanced's scheme pills and port, the nearby rows and the phone card; the code and password pages with the code card (QR, code, wait marks, pairing line); Rust keeps the focused control above the on-screen keyboard; a failed open shows the error state (see rust-pages); the HTTP and leave dialogs stay XAML. Stats: the open page's JSON (focus_name) + app memory and handles; `rust-ui trueline` exports it
./scripts/bale-debug.sh rust-profiles [stats] # Who's watching / Manage profiles are a page of native/bale-app in RustAppPage (title, pictures, names, buttons; a failed open shows the error state, see rust-pages); the loading screen, PIN pad and dialogs stay XAML over the Rust page: the open page's JSON + app memory and handles; `rust-ui trueline` exports it
./scripts/bale-debug.sh rust-settings [stats] # Settings (categories, rows, the sample line, the choice panels and the accent chooser) is a page of native/bale-app (`settings_page.rs`) in RustAppPage; it, Settings › Accounts and Change account are drawn by native/bale-ui only (their XAML twins were deleted; Change account's error line is XAML drawn by Rust over its slot; a failed open shows the error state, see rust-pages); the dialogs stay XAML: the open page's JSON + app memory and handles; `rust-ui trueline` exports it
./scripts/bale-debug.sh rust-detail [stats]   # every title's Detail is a page of native/bale-app in RustAppPage (the only Detail page; a title opened without a known type shows the loading skeleton, then its type's layout; a failed open shows the error state, see rust-pages): the open page's JSON (kind "detail": state, loading_shape (the skeleton's: "series", "movie" or "none"), loading_section (the episodes still waiting for their seasons), empty_section (a season without episodes), zone, action, section, column, pictures held, GPU memory) + app memory and handles; `rust-ui trueline` exports it, the skeleton and the waiting episodes too
./scripts/bale-debug.sh rust-ui trueline [out.json]  # the open Rust landing or grid page at rest as Trueline screen JSON (epx, from GET /rust-ui-trueline); pair it with scripts/xbox-screenshot.sh as the "picture", scale = screenshot pixels per epx (read from the picture: 4 at 4K, 2 at 1080p). Home has none
./scripts/bale-debug.sh targets               # controls goto can reach
./scripts/bale-debug.sh tree                  # visible element tree with bounds
./scripts/xbox-screenshot.sh out.png          # what's on the TV
./scripts/xbox-logs.sh                        # the log file (survives crashes)
```

For playback setup, prefer `home` + `open`/`play` using content ids from `bale-cli search/detail`.
Home/Open wait up to 30 seconds; Play waits up to 90 seconds for ready/error. `start=` specifies
source seconds without resume rewind. All require the already selected profile. After two navigation
failures in a row, stop and use `home`/`open` instead of retrying keys. Use `navlog` and the local
`${XDG_STATE_HOME:-$HOME/.local/state}/bale-debug/commands.log` (override: `BALE_DEBUG_COMMAND_LOG`)
for diagnosis. The script logs each invocation, status and first response line with URLs/credentials
and typed text redacted; HTTP 404/408/409 also warn on stderr when stdout is redirected.

Use `targets` and `goto` only to get into position for a test. `goto` matches a control's name,
automation name or read text (case-insensitively); append `#N` for the Nth match. It refocuses once when
a rail redirects entry to its remembered item, and exits non-zero on no match or if focus still lands
elsewhere, so chain the next keys with `&&`. Drive the behavior under test with real `key`/`press` input,
not `goto`.

`layout` shows the active and saved preview settings. `margin=tvos|48` and `text=tvos|floor|default`
apply on the next launch.
`layout reset` restores the preview defaults.

Card badges have no layout previews: they follow the server's card-overlays settings (see `overlays` below).

`overlays` (`GET /overlays`) prints how card badges are drawn: the source of the card-overlays document (`profile`,
`server-default` or `built-in` Classic), whether badges are enabled, the preset, the document itself, the computed
badge sizes for a poster and a wide card (scale, font, padding, border, gap, inset, radius in epx). The Rust pages draw
the badges with these sizes.
