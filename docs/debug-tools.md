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
./scripts/bale-debug.sh media-fault empty-tail=3  # next HLS mount: the playlist's last 3 segments hold no media (server 4bee8f8)
python3 -I scripts/serve-media.py ./test-clips --port 8765  # read-only HTTP ranges; see --help for bind/firewall
./scripts/bale-debug.sh play                  # no id: resume the active player after a paused seek
./scripts/bale-debug.sh navlog [N]            # last 1–200 page/input/player events, default 50
./scripts/bale-debug.sh wait page Detail      # wait up to 8 s, then print where (also loaded / text / focus)
./scripts/bale-debug.sh wait --timeout 12000 text "Clear filters"  # 0–15000 ms; HTTP 408 keeps the where body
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
./scripts/bale-debug.sh rust-home stats       # bale_ui.dll's measurements (JSON) + Bale's app memory and handles; open/close it repeatedly to look for leaks
./scripts/bale-debug.sh rust-grid on          # the grid pages open as RustGridPage (drawn by native/bale-ui, real data and artwork) instead of CatalogGridPage: History, Watchlist and Favorites (profile menu and For You's saved lists, with Sort/Filter pills whose panels stay XAML), Explore all, a Collection, a library's Collections (shelves) and a library's Browse (A–Z column drawn by Rust); kept across starts, on by default; takes effect on the next open
./scripts/bale-debug.sh rust-grid off         # back to the XAML grid
./scripts/bale-debug.sh rust-grid [stats]     # the switch + the open page's JSON (kind "grid": cards, pictures held, GPU memory) + app memory and handles; open/leave a grid page repeatedly to look for leaks
./scripts/bale-debug.sh rust-landing on       # Home, a library's Recommended and For You open as RustLandingPage (hero, rows, Explore all, collection cards drawn by native/bale-ui; top bar, Back and Detail as BrowsePage) instead of BrowsePage; kept across starts, on by default; takes effect on the next tab change. Not there yet: the card menu
./scripts/bale-debug.sh rust-landing off      # back to BrowsePage
./scripts/bale-debug.sh rust-landing [stats]  # the switch + the open page's JSON (kind "landing": rows, hero, pictures and backdrops held, GPU memory) + app memory and handles
./scripts/bale-debug.sh rust-detail on        # a movie's Detail opens as RustDetailPage (hero with the playback summary, action row, Cast & Crew, Trailers & More, the collections row and Related drawn by native/bale-ui under the back bar; Play, Start Over, Trailer, Watchlist, cards and Back by the host) instead of DetailPage; series, seasons and episodes stay on DetailPage; kept across starts, on by default. Not there yet: the synopsis reader, More, the playback selectors, the Details facts, the person page
./scripts/bale-debug.sh rust-detail off       # back to DetailPage
./scripts/bale-debug.sh rust-person on        # a person's page opened from the Rust Detail's Cast & Crew opens as RustPersonPage (info box, bio, filter pills and the filmography grid drawn by native/bale-ui; the bio reader stays XAML) instead of PersonPage; kept across starts, on by default
./scripts/bale-debug.sh rust-person off       # back to PersonPage
./scripts/bale-debug.sh rust-person [stats]   # the switch + the open page's JSON + app memory and handles; `rust-ui trueline` exports it
./scripts/bale-debug.sh rust-search on        # the top bar's Search opens RustSearchPage (filters, count, People rail and results drawn by native/bale-ui; the text field and its Clear button stay XAML) instead of SearchPage; kept across starts, on by default
./scripts/bale-debug.sh rust-search off       # back to SearchPage
./scripts/bale-debug.sh rust-search [stats]   # the switch + the open page's JSON + app memory and handles; `rust-ui trueline` exports it
./scripts/bale-debug.sh rust-player on   # the player's on-screen controls drawn by native/bale-ui (title, timeline bar with chapter gaps, times, buttons); video, pipeline, subtitles, stats pane and every action stay C#; kept across starts, on by default
./scripts/bale-debug.sh rust-player off  # back to the XAML controls
./scripts/bale-debug.sh rust-player [stats]  # the switch + the open page's JSON (visible, focus_name) + app memory and handles
./scripts/bale-debug.sh rust-calendar on   # the Calendar drawn by native/bale-ui: header (month button, filter, day strip sliding one day per move) and the selected day (release cards with their art, loading tiles, empty day, error with Retry); picker, filter menu, data and every action stay C#; kept across starts, on by default
./scripts/bale-debug.sh rust-calendar off  # back to the XAML header
./scripts/bale-debug.sh rust-calendar [stats]  # the switch + the open page's JSON (focus: month, filter, strip or grid; focus_card, focus_name, day_state, day_cards, cards_made, pictures_shown) + app memory and handles
./scripts/bale-debug.sh rust-home-sections on   # Customize Home (Settings › Appearance › Home sections) drawn by native/bale-ui: title, the Add row / Options / Done pills, the row cards (grip, name, Server/Yours tag, count, thumbnails, eye; hidden rows dimmed under HIDDEN (N); a grabbed row's up/down chevron), the message and the hint line, the list scrolled and faded as the XAML one; the editor, the row options and Add row panels, the reset prompt, saving and every action stay C#; kept across starts, on by default
./scripts/bale-debug.sh rust-home-sections off  # back to the XAML page; on or off takes effect the next time Customize Home opens, not on the open page
./scripts/bale-debug.sh rust-home-sections [stats]  # the switch + the open page's JSON (mode, focus pill/row, focus_index, focus_name, grabbed, rows, visible_rows, thumbnails_shown, scroll_epx) + app memory and handles
./scripts/bale-debug.sh rust-requests on   # the Requests page drawn by native/bale-ui: the marquee (title, facts, overview, status, stage track), the rows of request posters (badge, title, status or year; the focused row pinned at the band's top), the loading skeleton, the empty page and the error with Retry; art and tint, the toast, the long-press action dialog, data and every action stay C# (Select is timed by C#: a short press opens, a held one or Menu opens the dialog); Request Detail opened from it is the Rust Detail page with the request parts (ui-pages B.2 item 11, PM-Req); kept across starts, on by default
./scripts/bale-debug.sh rust-requests off  # back to the XAML page
./scripts/bale-debug.sh rust-requests [stats]  # the switch + the open page's JSON (state, rows, focus_row, focus_card, focus_name, cards_made, pictures_shown) + app memory and handles; on Request Detail (drawn as the Rust Detail page, ui-pages B.2 item 11) also a "Request detail:" line: state, primary and second action (kind, label, status icon), focus, submitting/cancelling/following, rail cards and the shown alert
./scripts/bale-debug.sh show requests sample  # the Requests page with built-in rows on any server (also without Requests): no feed read, Select on a card and the Cancel/Remove dialogs only show "Sample page: nothing was sent"; refused while a Requests page is open
./scripts/bale-debug.sh rust-dialogs on   # plain dialogs (SkylineModalDialog: Sign out, Leave Bale? and the other confirmations without a body control or the synopsis reader; the About link dialog with its QR code and address; the PIN pad at the XAML card's places, its profile picture staying XAML — `show profile pin` opens it over the disposable fixture household, primary PIN 1234, without touching a real profile) drawn by native/bale-ui in a slot of their own, over Rust and XAML pages: scrim, card, title, message, up to three buttons; focus starts on the dialog's safe button; what the buttons do, Back on release and the focus boundary stay C#; kept across starts, on by default; applies to the next dialog opened
./scripts/bale-debug.sh rust-dialogs off  # back to the XAML dialog
./scripts/bale-debug.sh rust-dialogs [stats]  # the switch + the open dialog's JSON (buttons, focus_index, focus_name, title, message, card_epx)
./scripts/bale-debug.sh rust-pages [stats|fail-on|fail-off]  # the Rust pages' open failure (behavior-spec ST-6): `fail-on` makes every open of Search, a person's page, a grid page and a landing (Home, For You, a library's Recommended) fail until `fail-off`, as a real failure would (one line in the log per attempt, kept as the last open failure); the page then shows the error state in plain XAML, "This page couldn't open" with Retry focused, which opens the Rust page again in place (so it fails again while fail-on is set); Back works as usual; Detail keeps its fallback to DetailPage and is not affected; not kept across starts; prints whether forced failure is on and the last open failure
./scripts/bale-debug.sh rust-shell [stats|fail-on|fail-off]  # the shell's top bar (wordmark, tabs, avatar with its picture or initial) and its Library, For You and profile menus drawn by native/bale-ui, the menus from models ShellPage sends (Rust lays them out, keeps the library list's scroll, draws the shadows and runs the Library/For You 120 ms open/close in composition; the profile menu shows and hides at once, as XAML's); menus hang from the Rust bar's tab positions; keys and focus run in bale_core's shell model (focus sits on one invisible host, `RustShellFocus`; navlog `key shell …` and `focus shell …` lines trace it; the debug `focus=` reads `rust shell <focus>`); always on (no switch) and, since step 4b-2, the only bar: there is no XAML bar or menus; places come from the layout tokens, rows, labels (also Narrator's names on `RustShellFocus`) and actions from ShellPage's menu data; if the bar fails to open there is no bar (one error in the log per attempt; stats then say `down` with the last open failure), Back still navigates, and the next page or app resume tries again; `fail-on` closes the bar as failed and makes every open fail until `fail-off` (which opens it again at once), to check that path; it prints whether the bar is up (`rust`) or `down`, the bar's size and scale, tab count and focused tab, the keys (`rust shell <focus> menu=<menu>`, or `none (no bar)`), the profile menu's rows, focused row and label line, and the cascade Rust draws with its rows, focused column and row and measured lines
./scripts/bale-debug.sh rust-profile-editor on   # New/Edit profile drawn by native/bale-ui (title, rows, Save/Delete, the card's name and Change picture, the description); the name box and picture stay XAML over their places; also Choose a picture (title, style pills, Shuffle, pictures, big picture and name; Select on a picture or Initials sets the editor draft only, Save saves); loading, option panels, PIN pad and delete dialog stay XAML; kept across starts, on by default
./scripts/bale-debug.sh rust-profile-editor off  # back to the XAML editor
./scripts/bale-debug.sh rust-profile-editor [stats]  # the switch + the open page's JSON (focus_name) + app memory and handles
./scripts/bale-debug.sh rust-signin on        # the sign-in pages drawn by native/bale-ui: server entry (column, buttons, nearby rows, phone card), the code page's column and the password form; the text boxes stay XAML over their places; Advanced, the code card and the dialogs stay XAML; stats name the focus (focus_name); kept across starts, on by default
./scripts/bale-debug.sh rust-signin off       # back to the XAML page
./scripts/bale-debug.sh rust-signin [stats]   # the switch + the open page's JSON + app memory and handles; `rust-ui trueline` exports it
./scripts/bale-debug.sh rust-profiles on      # Who's watching / Manage profiles drawn by native/bale-ui (title, pictures, names, buttons); the page keeps its logic, the PIN pad and its dialogs over the Rust page; kept across starts, on by default
./scripts/bale-debug.sh rust-profiles off     # back to the XAML picker
./scripts/bale-debug.sh rust-profiles [stats] # the switch + the open page's JSON + app memory and handles; `rust-ui trueline` exports it
./scripts/bale-debug.sh rust-settings on      # Settings' title, categories and rows (headers, results, the sample line) drawn by native/bale-ui; the page keeps every setting, and its panels and sub-pages open over the Rust page; kept across starts, on by default
./scripts/bale-debug.sh rust-settings off     # back to the XAML Settings
./scripts/bale-debug.sh rust-settings [stats] # the switch + the open page's JSON + app memory and handles; `rust-ui trueline` exports it
./scripts/bale-debug.sh rust-detail [stats]   # the switch + the open page's JSON (kind "detail": zone, action, section, column, pictures held, GPU memory) + app memory and handles; `rust-ui trueline` exports it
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

`layout` shows the active and saved preview settings. `margin=tvos|48`, `text=tvos|floor|default`
and `detail-scrim=default|art` apply on the next launch. `bottom-hint=glow|ghost|off` applies live.
`layout reset` restores the preview defaults.

Card badges have no layout previews: they follow the server's card-overlays settings (see `overlays` below).

`overlays` (`GET /overlays`) prints how card badges are drawn: the source of the card-overlays document (`profile`,
`server-default` or `built-in` Classic), whether badges are enabled, the preset, the document itself, the computed
badge sizes for a poster and a wide card (scale, font, padding, border, gap, inset, radius in epx) and, for the focused
card, its badges per position. Kinds the renderer cannot draw yet are listed in `CardOverlayLayer`.

`layout-check [page=auto|home|library|foryou|detail-movie|detail-series|grid] [tolerance=0..4]` compares the resting layout v2
page with the positions `LayoutTokens` computes (`Bale.Core.Layout.LayoutCheck`, through `GET /layout-check`), so
the spec numbers need no hand measuring. It prints one `PASS`, `FAIL` or `MISS` (element not found) line per check
with the measured and expected epx, then notes and a `result: PASS|FAIL` line, and exits 1 on any failure. `page=auto` (the default) names the page from the app:
Home, a library landing, For You (the same landing checks), or Detail as `detail-series` when it shows season tabs
and `detail-movie` otherwise. Catalog grids and Search report as `grid`. A named page must match the app. The tolerance defaults to 0.5 epx; icon and
label centre lines always allow 1 epx. It checks:

- Catalog grids and Search: the initial catalog title line, resting poster boxes in both rows, and the empty
  message centre when shown. In Search with People results, focus a poster to bring the grid to its resting lines.
- Info box (from the shared hero layer): logo slot (`TitleSlot`), metadata row, synopsis (with its width) and
  details line: left edge, top and height of each band. A missing synopsis or details line is a note, not a failure.
- Detail: the action row band, and per action button its top, height, icon centre and label optical centre
  (the label's baseline minus `LabelOpticalCentreAboveBaseline`) against the button's centre line.
- First row: the shown row that holds focus, else the one nearest the first-row line (rows scrolled above the
  viewport stay in the tree and are never taken); its heading (season tabs on a series) at the first-row line, its left edge and height; the first
  row's cards left to right: slot left and width, artwork left, top, width and height; the faded next card's slot.
- Content edges: no visible text or card left of the content left or right of the content right, except the
  faded next card and texts that start in its slot, and on a scrolled row texts that end before the first slot (the faded previous card). Only crossings are listed; a note counts what was checked.
  Text is measured by its own extent, not a stretched TextBlock's box.
- Focus rings on screen end inside the safe area; the nearest section below the first row, by position, starts at
  y 540 or below. Elements wholly above the safe top or from y 540 down are not on screen and are not checked.

Run it on a resting page: no menu open, rails not scrolled sideways (`wait loaded` first). On a landing it also
works after moving down the rows, since it measures the row on the first-row line. The focused control
is part of the check, since its ring must stay inside the safe area. A page without a first row yet answers HTTP 409.

`scroll-row [offset=-4..4|slow=1..60|reset]` holds the focused row between cards so the layout v2 edge fade can be
checked in a console screenshot (~1 s) instead of mid-scroll (`DebugServer.ScrollRow.cs`, geometry in
`Bale.Core.Layout.ScrollRowProbe`, through `GET`/`POST /scroll-row`). The row is the MediaRail that holds focus
(scrolled sideways) or a MediaGrid's GridView (scrolled vertically). A ListView rail (Detail, Calendar, Search) or a grid
moves only its ScrollViewer, with a non-animated `ChangeView`; a rail view on the Rust rail model (Home, landings, compact
For You) moves only its card strip (`RailView.DebugPark`), never the model's offset, so the next Left/Right slides from
the parked spot to the model's next slot. Focus and the edge fade are left alone, so the fade is seen as it really behaves.

- No args: the row's title, offset and scroll range in epx, card pitch (a rail's layout v2 slot pitch; a grid's
  row pitch as its wrap panel lays out the realized rows) and the offset in cards.
- `offset=0.5`: park the row that many card pitches past its resting offset (`-0.25` goes back), clamped to the
  scroll range. Further `offset=` calls measure from the same resting offset. It stays there until the next key
  press (real or `press`/`key`), after which the page scrolls as usual.
- `slow=10`: walk the row forward by exactly one card pitch in 50 ms steps over that many seconds, then rest there
  (less than a card at the row's end). The call returns at once; a second call, a key press or `reset` cancels it.
- `reset`: cancel a slow walk and return a parked row to its resting offset.

Layout v2 off, no focus, or focus outside a row or grid answers HTTP 409. Screenshot with the console tools while
the row is parked, then `scroll-row reset`.
