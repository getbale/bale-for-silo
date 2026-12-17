#!/usr/bin/env bash
# Drives and inspects Bale on the console through its development debug server (Services/DebugServer.cs).
# Requires XBOX_HOST to be set to the console host.
#
#   scripts/bale-debug.sh log                   follow the live log (Ctrl+C to stop)
#   scripts/bale-debug.sh press down a          press buttons in order: up down left right a b menu view lb rb lt rt
#   scripts/bale-debug.sh key enter             keystrokes by name: enter escape tab down back f5...
#   scripts/bale-debug.sh type dune             type text as real keystrokes
#   scripts/bale-debug.sh focus                 focused element, text, and v2 landing card geometry and caption state
#   scripts/bale-debug.sh where                 page, overlays, focus, status and on-screen controls
#   scripts/bale-debug.sh home                  fresh Browse/Home for the active profile; clear the back stack (never selects a profile)
#   scripts/bale-debug.sh open <content-id> [file=<fileId>]  load Detail, select an exact version, and focus Play
#   scripts/bale-debug.sh play-url <url> [start=<s>] [sub=<n>]  debug HTTP file through the real player; no Silo session; wait for ready/error;
#                                               sub= mounts embedded image subtitle stream n (FFmpeg index) through the bitmap sink
#   scripts/bale-debug.sh play <content-id> [file=<fileId>] [start=<seconds>]  normal Detail Play path; wait for player ready/error
#   scripts/bale-debug.sh alive                 is Bale running (Device Portal), does its debug port answer, newest crash dump
#                                               Any command whose debug-port request fails says why: not running (crashed/closed),
#                                               hung (process alive, port silent) or console unreachable. Requests with --max-time 20+
#                                               check every 5 s that Bale is still running and stop early if it is gone.
#   scripts/bale-debug.sh navlog [N]            last 1–200 navigation/input/player events (default 50), oldest first
# Every invocation appends a safe command/status/first-response line to
# ${XDG_STATE_HOME:-$HOME/.local/state}/bale-debug/commands.log (override: BALE_DEBUG_COMMAND_LOG).
# URLs/credentials and typed text are redacted. HTTP 404/408/409 also warn on stderr.
#   scripts/bale-debug.sh stats                 all current player rows as Label: value, including overlay-hidden rows marked [hidden]
#   scripts/bale-debug.sh frame-trace [reset]   last 300 software-video late deliveries: stream waits, GC pauses, delivery gaps or other; reset clears trace/totals
#   scripts/bale-debug.sh threads [seconds]     per-thread CPU over 1–30 s (default 10), in cores, grouped by thread name or start module; plus whole process
#   scripts/bale-debug.sh stats-rows [list|hide <labels>|show <labels>|only <labels>|reset]
#                                               list (default) shows each current label on/off; changes affect only the overlay, immediately
#                                               labels are one comma-separated argument, exact and case-insensitive; unknown labels are allowed and reported
#                                               example: stats-rows hide "Read-ahead,Stream reads,Dropped (engine)"; only also hides future unlisted rows; all rows are visible by default
#                                               memory only, resets on app restart; works before a player opens; stats/where always keep every row
#   scripts/bale-debug.sh wait page Detail      wait for a page name containing Detail, then print where
#   scripts/bale-debug.sh wait loaded           wait for visible loading indicators to disappear
#   scripts/bale-debug.sh wait text "Clear filters"  wait for visible text (case-insensitive)
#   scripts/bale-debug.sh wait focus Play       wait for a focused description containing Play
#   scripts/bale-debug.sh wait --timeout 12000 loaded  default 8000 ms; 0–15000; timeout prints where and fails
#   scripts/bale-debug.sh ffmpeg <mode>         next real-player attempt: policy (default)|direct|off; memory only, HLS unchanged
#                                               direct: every direct mount demuxes with FFmpeg, video still system (hardware) decoded
#   scripts/bale-debug.sh delivery [hls|progressive|auto]   next playback attempts: force HLS or the progressive remux, or restore auto (default); memory only until reset/restart; no args = status
#   scripts/bale-debug.sh ffmpeg-tune [decoder=auto|system|software|default] [tonemap=off|bt2390|hable|default] [colorinfo=on|off|default] [readahead=on|off|default] [readsize=N|default] [prefetch=N|default] [buffer=ms|default] [ahead=N|default] [delay=N|default] [prio=N|default] [maxres=0|1|default] [dpb=N|default] [hdr=on|off|default] [fastseek=on|off|default] [pool=stream|ffmpeg|default] [white=nits|default] [grain=dav1d|d3d11|off|on|default] [threads=N|default] [swfallback=on|off|default] [d3d12probe=on|off|default] [switchinplace=on|off|default] [pcmtype=on|off|default] [dolbytype=1|2|off|default] [truehd=on|off|default] [flac=on|off|default] [swr=on|off|default] [opus=on|off|default] [vorbis=on|off|default] [dvdsub=on|off|default] [dvbsub=on|off|default] [codecpar=on|off|default] [dolbysys=on|off|default] [demux=play|shadow|packets|off|default] [dolbyreopen=on|off|default] [startstack=0..64|default] [alac=on|off|default] [mp2=on|off|default] [pcm=on|off|default]
#                                               switchinplace=off: skip the release in-place audio switch (bale_audio_switch_in_place unset, no feed); on/default = release
#                                               opus=on: wrapper bale.112 bale_opus_decoder=1 (Opus decoded by bale_gpu instead of FFmpeg); off/default = release (unset)
#                                               vorbis=on: wrapper bale.113 bale_vorbis_decoder=1 (Vorbis decoded by bale_gpu instead of FFmpeg); off/default = release (unset)
#                                               swr=on: wrapper bale.111 bale_swr=1 (decoded audio converted by bale_gpu instead of swresample); off/default = release (unset)
#                                               flac=off: leave wrapper bale.110 bale_flac_decoder unset (FFmpeg's FLAC decoder); on/default = release (bale_gpu decoder)
#                                               truehd=off: leave wrapper bale.108 bale_truehd_decoder unset (FFmpeg's TrueHD decoder); on/default = release (bale_gpu decoder)
#                                               pcmtype=off: leave wrapper bale.104 bale_pcm_uniform_type unset; on/default = release (=1 on direct plays: decoded audio as float 48 kHz 7.1)
#                                               dolbytype=1|2|off: wrapper bale.103 bale_dolby_uniform_type (1 = AC-3 as E-AC-3, 2 = also max Dolby channels; off = unset) on direct plays; default = release (2)
#                                               swfallback=on: H.264/HEVC/VP9 the console's decoder can't take (4K H.264, H.264 High 10/4:2:2/4:4:4, HEVC RExt/12-bit,
#                                               VP9 profile 1/3) decode in FFmpeg software even past the release envelope (release: the claimed envelopes,
#                                               4:2:2/4:4:4 up to 30 fps, else refused to the server; off = default), through the route's console stage (tone
#                                               map, downscale); decoder=software also takes them, without the stage; docs/software-decode.md
#                                               d3d12probe=on: wrapper 2.1.0-bale.82+ logs "Bale d3d12va probe" per hardware video stream (D3D12 video decode support); decoding unchanged
#                                               threads 0–16 = FFmpeg software decoder threads (0/default = logical CPU count, 8 on the console); software video only
#                                               white 80–400 = SDR white (nits) of the console tone map: Bale's stage and rav1g's display pass (bale_tonemap_white_nits, wrapper 2.1.0-bale.77+);
#                                               wins over Settings › Playback › SDR Brightness for tone-mapped mounts; white=default returns to that setting (Default = 100 nits, key unset)
#                                               colorinfo on/off = compressed system-video colour/HDR metadata, wrapper 2.1.0-bale.26+; default removes the key; no decoder override required
#                                               hdr on/off = FFmpegInteropX HdrSupport Enabled/Disabled; hdr default = Automatic
#                                               no args = current overrides; omitted keys unchanged; default restores that key's release setting
#                                               next FFmpeg player attempt only; on = 64 MiB / 30 s, readsize 16384–1048576 bytes, prefetch 2–16 blocks, buffer = MediaStreamSource.BufferTime 0–5000 ms (FFmpegInteropX sets 0)
#                                               software video only: ahead 0–64 decoded frames (0=off), delay 0–64 dav1d frames (0=dav1d default)
#                                               prio 0–2 (0=off, 1=THREAD_PRIORITY_ABOVE_NORMAL, 2=THREAD_PRIORITY_HIGHEST); software video only, release default unset
#                                               grain=default: GPU (d3d11 default); on/dav1d: dav1d; off: export-only (software video; wrapper 2.1.0-bale.10+)
#                                               software AV1 uses D3D11 CPU output and GPU grain
#                                               system/passthrough video only: maxres 0–1, dpb 0–16 (0=unset); both default unset, opt-in pending wrapper release/repin
#                                               software-video release defaults: ahead=16, buffer=1000 ms, delay unset; above 1080p (width >1920 or height >1080) ahead=8, buffer=500 ms, delay=6
#                                               key i / where show applied settings and demand block waits (count/max/total ms)
#   scripts/bale-debug.sh asstest [ms out.png]   libass in bale_gpu.dll: version, DirectWrite font lookups/fallback, render timings; with ms, saves the probe script frame as PNG
#   scripts/bale-debug.sh rust                   Rust loader + GPU film grain: hardware/self-tests, 1080p correctness, 1080p/4K GPU and CPU timings (120 s timeout)
#   scripts/bale-debug.sh mem [gc|peaks-reset]   GC/app/Xbox memory (App memory level, held pressure, memory events) + GPU ledger; gc collects, peaks-reset resets ledger peaks
#     Memory split: app total = counted video + live Rust heaps (core/gpu; rav1g n/a) + GC committed + approximate decoded artwork + other; missing counters stay in other (DEBUG_SERVER only).
#   scripts/bale-debug.sh mem pressure [<MiB>|gpu <MiB>|release]   hold more memory until released (MiB 1-4096, adds up): native 64 MiB blocks,
#                                               committed and touched, or gpu = D3D11 textures on a Bale-owned device (the first gpu request is >= 128 MiB:
#                                               its two timing textures); refused past AppMemoryUsageLimit - 200 MiB; release frees it all; no args = what is
#                                               held; memory only (docs/ui-memory.md, "Memory pressure")
#   scripts/bale-debug.sh net [rcvbuf=4m|default]  socket receive buffer for Bale connections (saved; next launch)
#   scripts/bale-debug.sh speed [check|test]     connection speed test state; check = read + due quick test; test = Test speed (accurate, manual)
#   scripts/bale-debug.sh buffering [stall [ms]]   buffering-quality state; stall = inject a network stall (default 8000 ms; >= 6000 lowers on Auto)
#   scripts/bale-debug.sh rusthttp               Rust HTTP spike: download the speed probe with bale_core's Rust HTTP/TLS stack for 10 s (JSON report)
#   scripts/bale-debug.sh fetchbench [blocks]     Rust HTTP spike: while an original plays, 1 MiB range fetches (3 in flight) via C# then Rust then Rust then C#; latency summary
#   scripts/bale-debug.sh rust-home [close|stats] the Rust Home page (native/bale-ui) over the page shown; close goes back; stats: its JSON, app memory, handles
#   scripts/bale-debug.sh rust-landing [on|off|stats] Home, a library's Recommended and For You drawn by native/bale-ui (kept across starts, on by default); stats (default): the switch, the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-detail [on|off|stats]  a movie's Detail drawn by native/bale-ui (kept across starts, on by default); stats (default): the switch, the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-search [on|off|stats]  the top bar's Search drawn by native/bale-ui around a XAML text field (kept across starts, on by default); stats (default): the switch, the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-calendar [on|off|stats]  the Calendar's header and day grid drawn by native/bale-ui; picker, filter menu, data and every action stay C# (kept across starts, on by default); stats (default): as rust-search
#   scripts/bale-debug.sh rust-pages [stats|fail-on|fail-off]  fail-on: every Search, person, grid and landing page open fails, so the page shows "This page couldn't open" with Retry (ST-6) until fail-off
#   scripts/bale-debug.sh rust-shell [stats|fail-on|fail-off]  the shell's top bar and its menus drawn by native/bale-ui (the only bar): the bar's size, tabs, menus, keys and drawing; fail-on/off force the bar-down path
#   scripts/bale-debug.sh rust-dialogs [on|off|stats]  plain dialogs (Sign out, Leave Bale?, other confirmations) drawn by native/bale-ui over any page; buttons' actions, Back and focus boundary stay C# (kept across starts, on by default, applies to the next dialog); stats (default): the switch and the open dialog's JSON
#   scripts/bale-debug.sh rust-home-sections [on|off|stats]  Customize Home's title, pills, row cards and hint drawn by native/bale-ui; editor, panels, reset prompt, saving and every action stay C# (kept across starts, on by default); stats (default): as rust-search
#   scripts/bale-debug.sh toast {requests|exit|version|buffering|card|card-status|sample}  show a toast as its caller does (requests on Requests, version/buffering in the player, the rest anywhere; sample: two lines; card-status: the card menu's failed-action line, not a toast); rust-ui stats prints its state
#   scripts/bale-debug.sh rust-requests [on|off|stats]  the Requests hero and poster rails use the shared Rust landing; toast and page drawn by Rust, request actions handled by C# (kept across starts, on by default); stats (default): as rust-search
#   scripts/bale-debug.sh rust-player [on|off|stats]  the player's on-screen controls drawn by native/bale-ui; reports Rust notices, errors and the debug stats pane (kept across starts, on by default); stats (default): as rust-search
#   scripts/bale-debug.sh rust-profile-editor [on|off|stats]  New/Edit profile and Choose a picture drawn by native/bale-ui; the page keeps its logic, name box, picture, panels and dialogs (kept across starts, on by default); stats (default): as rust-search
#   scripts/bale-debug.sh rust-signin [on|off|stats]  the sign-in server page drawn by native/bale-ui; MainPage keeps its logic and text boxes (kept across starts, on by default); stats (default): as rust-search
#   scripts/bale-debug.sh rust-profiles [on|off|stats]  Who's watching drawn by native/bale-ui; the page keeps its logic, PIN pad and dialogs (kept across starts, on by default); stats (default): as rust-search
#   scripts/bale-debug.sh rust-settings [on|off|stats]  Settings' title, categories and rows drawn by native/bale-ui; the page keeps its logic and panels (kept across starts, on by default); stats (default): as rust-search
#   scripts/bale-debug.sh rust-person [on|off|stats]  a person's page opened from the Rust Detail's Cast & Crew drawn by native/bale-ui (kept across starts, on by default); stats (default): the switch, the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-ui trueline [out.json]  the open Rust landing, grid or Detail page at rest as Trueline screen JSON
#                                                   (epx; stdout, or saved to out.json). For Trueline's "picture", take
#                                                   scripts/xbox-screenshot.sh at the same moment; its "scale" is the
#                                                   screenshot's pixels per epx (screenshot width / screen.width: 4 for
#                                                   4K output, 2 for 1080p): read it from the picture, don't assume it
#   scripts/bale-debug.sh rust-grid [on|off|stats] History, Watchlist, Favorites, Explore all, Collections, Library Browse drawn by native/bale-ui (kept across starts, on by default); stats (default): the switch, the open page's JSON, app memory, handles
#   scripts/bale-debug.sh gc                     GC mode, playback lease, total pauses and last full-blocking/background/ephemeral collections
#   scripts/bale-debug.sh gc latency <batch|interactive|sustained|default>  change latency app-wide now; default restores the saved pre-playback mode; playback acquires sustained automatically
#   scripts/bale-debug.sh frame-delivery [native|managed|off]  next playback attempt's observer; default native, on aliases native; memory only (restart resets); no args = status
#   scripts/bale-debug.sh frame-log [on|off]    next playback attempt: one bale.log line per video sample record (frame: t= pts= dur= pos= lead= kind= flags=) and per engine
#                                               playback event (frame-event: t= kind= pos=); t = QueryPerformanceCounter ms, pts/dur/pos = 100 ns ticks, lead = ms; join with the
#                                               fork's 'Bale rav1g stage' lines on pts; needs frame-delivery native; default off, memory only; no args = status (docs/player-plan.md)
#   scripts/bale-debug.sh start-budget [seconds=1..120|default] [hang=none|open|ready]  start budget per mount (45 s default) for new mounts; hang applies to the next mount only: open = its open never finishes, ready = MediaOpened never seen; memory only; no args = status + the current mount's budget
#   scripts/bale-debug.sh seek-watchdog [seconds=1..120|default] [hang=none|once]  seek watchdog per local seek (15 s default) for new seeks; hang=once: the next local seek is watched but never reaches the source (first time: same-plan remount at the target; armed again after it: failure replan); memory only; no args = status + the watched seek
#   scripts/bale-debug.sh media-fault [outage=0..600] [empty-tail=0..20]  outage: every Rust media request (range opens and blocks, HLS playlists and segments, progressive open) and open body read fails as a network error for that many seconds (0 ends it); empty-tail: the next HLS mount answers that many of a complete playlist's last segments itself with no media, as Silo does past a transcode's real end (0 disarms); memory only; no args = status + the Rust streams' recovery counters
#   scripts/bale-debug.sh player-backend [mediaplayer|engine]   next playback attempt's player: engine (default, as in release) = IMFMediaEngine with Bale's controls, MediaPlayer only if it cannot open the stream; mediaplayer = Windows MediaPlayer; memory only; no args = status
#   scripts/bale-debug.sh engine-target [auto|bgra|rgb10|fp16]   next engine attempt's swap-chain format (MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT): auto (default, follows output-depth policy) | force bgra | rgb10 | fp16; wins over output-depth; memory only; no args = status
#   scripts/bale-debug.sh layout [margin=tvos|48] [text=tvos|floor|default] [detail-scrim=default|art] [bottom-hint=glow|ghost|off]  bottom-hint applies live; other options apply next launch
#   scripts/bale-debug.sh layout reset         clear the bottom hint now and restore remaining defaults on next launch
#   scripts/bale-debug.sh overlays             card overlays as Silo's settings say: source (profile|server-default|built-in), preset,
#                                               the document, computed badge sizes for poster and wide cards, the focused card's badges per position
#   scripts/bale-debug.sh layout-check [page=auto|home|library|foryou|detail-movie|detail-series|grid] [tolerance=0..4]
#                                               compare the resting page's layout v2 positions with LayoutTokens (info box, first-row line,
#                                               card slots, content edges, button centre lines, nothing of the next section above 540);
#                                               PASS/FAIL/MISS per check; exits 1 on any failure (docs/debug-tools.md)
#   scripts/bale-debug.sh scroll-row [offset=-4..4|slow=1..60|reset]
#                                               the focused row or grid: no args describes it (offset, card pitch, offset in cards);
#                                               offset=0.5 parks it half a card past its resting offset until the next key press or reset;
#                                               slow=10 walks it one card over 10 s in 50 ms steps; reset returns to rest (docs/debug-tools.md)
#   scripts/bale-debug.sh image-cache [on|off]       inspect or switch the decoded Home card cache
#   scripts/bale-debug.sh artwork-loads               image I/O and stream decode counts for recent page loads
#   scripts/bale-debug.sh focus-memory                show Home's remembered row/item ids and hints
#   scripts/bale-debug.sh reentry [reset|<name>=on|off ...]   Home re-entry memory ablations (cached shell coming back on Back): each name=off drops one piece of the return work; art-reuse=off brings back the old signed-URL art comparison everywhere; shell-cache=off builds a fresh shell and Home on every Back instead of putting the cached one back; home-tree=off (default in every build) drops Home's rails while covered and rebuilds them on return; home-tree=on retains the old cached tree; playback-teardown=off keeps cached menu trees during video; memory only, home-tree off and all others on after a restart; reset = production defaults; no args = status; names: read apply notify art-reuse watch marquee shadows fade overlap focus rail residency shell-cache home-tree playback-teardown (docs/ui-memory.md, "Home re-entry bisect", "Fresh shell and Home tree")
#   scripts/bale-debug.sh output-depth [display|source]   next engine mount's output: display (default, as in release) caps SDR P010 at HDMI depth (AV1 too since 11-26), keeps HDR passthrough at rgb10; source always gives P010 rgb10; NV12/unknown stay bgra; memory only; no args = status
#   scripts/bale-debug.sh av1-decoder [dav1d|rav1g]   next playback attempt's software AV1 decoder: rav1g (default, as in release since 11-26) = GPU decode on the fork's provider (bale_av1_decoder=1, 250 ms BufferTime, dav1d remount once at <=1080p on failure), only with a usable rav1g.dll | dav1d = CPU buffers/grain on D3D11, capped at 1080p; memory only; no args = status (+ whether rav1g.dll is packaged and usable)
#   scripts/bale-debug.sh rav1g-tune [inflight=1-8|default] [perf=on|frames|off|default] [parse=1|2|default] [outtex=0-64|default] [images=0-16|default] [display=on|off|default] [flush=on|off|default]   rav1g provider knobs (fork bale.87: flush=off drains only after a seek; fork bale.52: feeder units in flight, rav1g CPU/GPU ms in the delivery line, frames in parse; bale.56: player-side texture cap, 0 = none); rav1g route only; memory only; no args = status
#   scripts/bale-debug.sh stream-adapter [pooled|builtin|rust]  next playback attempt's stream adapter; default rust (C#: pooled/builtin), memory only (restart resets); no args = status
#                                               rust: the Rust range stream and Rust IRandomAccessStream (no managed code on reads; FFmpeg and Media Foundation)
#   scripts/bale-debug.sh present-engine [0-120] [present|frames|player]   next playback hands its routed source to IMFMediaEngine (0 = off): present = rendering mode on screen for N s, frames = frame-server for N s (every decoded frame counted), player = interactive engine player with sound, keys and a stats pane until Back (N just enables it); no args = status + last report
#   scripts/bale-debug.sh av1-claim [1080|2160|2160-dav1d]   next playback attempt's AV1 software-decode claim: 2160 (default, as in release since 11-26) adds rav1g's 2160p60 40 Mbps entry only with rav1g and a usable rav1g.dll; dav1d claims 1080p60 | 2160-dav1d = that entry with dav1d too (memory/stress tests only) | 1080 = 1080p60 only; memory only (restart resets); no args = status
#   scripts/bale-debug.sh network-limits [on|off|default|status]  whether the server's speed limits apply to the next playback; off
#                                               from the first play command until restart, so the server forces no transcode; no args = status
#   scripts/bale-debug.sh display-match [on|off|status]  match content HDMI resolution/refresh on the next playback; default off, memory only (restart resets); no args = status
#   scripts/bale-debug.sh hdr pretend|off|status  next attempt: pretend HDR10, skip HDMI switching for console SDR tone mapping; default off, memory only
#   scripts/bale-debug.sh idle-test [display-pulse|smtc-playing|smtc-stopped|status]  input-idle experiments: pulse a DisplayRequest or set the media session status (player's, else the view's); no args = status
#   scripts/bale-debug.sh webview-test [open-video|open-blank|close|status]  input-idle comparison: small WebView2 popup looping a muted sample or a blank page; no args = status
#   scripts/bale-debug.sh seek <seconds> [pause]  shared absolute-source seek (native/FFmpeg/HLS, reanchors outside the mounted window); optional pause
#   scripts/bale-debug.sh play                  resume the active native/FFmpeg/HLS player, including after seek <seconds> pause
#   scripts/bale-debug.sh pause                 pause the active player; play/pause/toggle print source/player positions and resulting state
#   scripts/bale-debug.sh toggle                toggle play/pause; fails if no player is mounted or it is still opening
#   scripts/bale-debug.sh key j                 player: skip back 10s (same as press lt); one skip per press, ignores repeats
#   scripts/bale-debug.sh key l                 player: skip forward 30s (same as press rt); passive bar/chip hides after 1200ms
#   scripts/bale-debug.sh key i                 player: toggle stats (same as press view); where includes counters even when hidden
#   scripts/bale-debug.sh caps [section]        installed decoders, GPU decode profiles, display modes, platform, audio mix and baseline
#                                               (section: video, gpu, audio, display, platform, device or graph)
#   scripts/bale-debug.sh audio-probe           audio passthrough probe: exclusive-mode IsFormatSupported for each IEC 61937 bitstream
#                                               (AC-3, E-AC-3, DTS, DTS-HD, TrueHD/MAT) and PCM format, the shared mix format and spatial audio;
#                                               never initializes the endpoint, so it is safe during playback (docs/audio-passthrough.md)
#   scripts/bale-debug.sh dts-probe <core-url|-> [clip-url...]  one-off DTS check: Media Foundation DTS decoder MFTs and a raw
#                                               DTS core decode in bale_gpu, then each clip through the system MediaPlayer (muted, ~3 s)
#   scripts/bale-debug.sh audio-tap {pre|post} <seconds> <out-prefix>  debug audio tap: arms the point for 1-30 s, waits until the
#                                               capture ends (full) or seconds + 5 s pass, then saves <out-prefix>.wav (float32
#                                               WAVE_FORMAT_EXTENSIBLE, the stream's channel mask) and <out-prefix>.json (event log:
#                                               blocks, gaps, discontinuities, switches, errors) and disarms. pre = the PCM the FFmpeg
#                                               wrapper hands to Media Foundation; post = after Media Foundation's decoders, before
#                                               the audio renderer (needs audio-tap effect on before the playback starts)
#   scripts/bale-debug.sh audio-tap [status]    both points' state and the POST effect
#   scripts/bale-debug.sh audio-tap effect {on|off}  insert the POST effect in every following engine open (memory only)
#   scripts/bale-debug.sh audio-out-test [seconds] [freq] [channels=2|6|8] [uisounds=off]  bale_gpu's exclusive-mode output (offload
#                                               fallbacks): a tone (default 440 Hz, 20-20000) on front L/R in PCM 24-in-32 at 48 kHz, 8 channels
#                                               by default (the console's 7.1), for 1-30 s (default 5), synced to a wall-clock video position;
#                                               reports create/Initialize HRESULTs and the path, period/buffer, clock drift, underruns, sync
#                                               corrections and the final status. Takes the endpoint: refused (409) during playback
#   scripts/bale-debug.sh audio-out-test variants [uisounds=off]  Initialize variants: offload first (exclusive within GetBufferSizeLimits,
#                                               shared), then flags/timing, properties, formats, AC-3/E-AC-3; a fresh client per row, released
#                                               without Start (nothing plays), 150 ms between rows; 409 during playback. uisounds=off: XAML UI
#                                               sounds off for the run (restored), as they may hold a shared stream on the endpoint
#   scripts/bale-debug.sh playtest <url> [seconds]  muted public http(s) stream probe (1–10 s, default 3)
#   timeout 300 scripts/bale-debug.sh playtest suite [seconds]  Chromium samples, one at a time
#                                               (the whole suite needs more than the usual timeout 20)
#   scripts/bale-debug.sh playtest-present <url|@file> [seconds] [target=bgra|fp16|rgb10] [hdr=on|off]  debug IMFMediaEngine rendering mode (windowless swap chain) on a full-screen panel (1–60 s, default 10); hdr=on switches HDMI to HDR10 first
#   scripts/bale-debug.sh playtest-engine <url|@file|suite> [seconds] [cs|rust|rust-ffmpeg] [target=bgra|fp16|rgb10]  debug IMFMediaEngine frame-server probe (1–60 s, default 3; rust = bale_gpu.dll port; rust-ffmpeg = FFmpeg software source)
#                                               target= (rust only, after seconds and mode; default bgra) sets the engine output format and texture; fp16/rgb10 read a centred crop back
#                                               about once a second and print HDR statistics with an hdr-range=preserved|clipped/sdr verdict (phase 0 of GPU tone mapping)
#   scripts/bale-debug.sh playtest-ffmpeg <url|@file|suite> [seconds] [mode] [threads=N] [10bit=on|off] [rate=R] [ahead=N] [delay=N] [prio=N] [maxres=0|1|default] [dpb=N|default] [hdr=on|off|default] [grain=dav1d|d3d11|off|on|default]
#                                               hdr=on|off forces the wrapper's HdrSupport Enabled/Disabled (default omitted = Automatic: HDR colour info only if HDMI is already BT.2020)
#                                               software mode uses CPU buffers and GPU grain on D3D11; grain=on/dav1d: dav1d; off exports only (wrapper 2.1.0-bale.10+)
#                                               debug FFmpeg probe (1–60 s, default 3; auto|software|system, default auto)
#                                               tuning after seconds/mode, any order: threads 0–16 (0=CPU count), rate 0.5–2.0 (default 1)
#                                               software video only: ahead 0–64 (0=off), delay 0–64 (0=dav1d default)
#                                               prio 0–2 (0=off, 1=THREAD_PRIORITY_ABOVE_NORMAL, 2=THREAD_PRIORITY_HIGHEST); software video only, default unset
#                                               system/passthrough video only: maxres 0–1, dpb 0–16 (0=unset); default = omitted, both unset unless supplied; pending wrapper release/repin
#                                               software mode defaults: ahead=16, GPU grain; delay unset (URI size unknown before open; use delay=6 for known above-1080p media)
#                                               auto/system retain wrapper defaults unless overridden; reports actual settings/output and software frame delivery
#   timeout 900 scripts/bale-debug.sh playtest-ffmpeg suite 15 software  same Chromium samples; allow 30 s create + 15 s open per clip
#   scripts/bale-debug.sh subtest <url> [native|ffmpeg] [seconds] [sidecar-url] [idx-url]  muted subtitle probe: lists
#                                               timed-metadata tracks and the cues each raises (text/image, timing, styling)
#                                               BALE_SUBTEST_SHOW=<track> plays full screen with Windows drawing that track
#   scripts/bale-debug.sh suboverlay [stats|events [N]|load <url> [font-url...]|clear]  Bale's own subtitle renderer over the open player:
#                                               load a subtitle file (.srt = SubRip, .vtt = WebVTT, else ASS/SSA; fonts are added first),
#                                               clear it, or print its counters (default); events: the last N (1-500, default 50)
#                                               image subtitle events the bitmap sink received since the last bind, oldest first, and totals
#   scripts/bale-debug.sh captions [cc|cc1|cc2|cc3|cc4|off]  in-band closed captions (CEA-608) of the open player: no args = the
#                                               where line's Captions: (offered channels, picked channel, the mount's decoder: its channel,
#                                               seen channels, packets, cues, attached, timing origin); ccN picks the subtitle menu's row of
#                                               CCN (cc = CC1, the one "CC" row of a stream with CC1 alone; 409 until that channel's captions
#                                               were found), off its Off row, all through the menu's own path (off also turns a server
#                                               subtitle off and saves Off as a pick does)
#   scripts/bale-debug.sh audio-track [<ordinal>]  no args = the playing file's audio tracks (<ordinal> <language> <codec>
#                                               <channels> [current]); an ordinal picks that track through the Audio menu's own
#                                               path and prints the track and local|feed|reopened|replanned|unchanged|refused
#   scripts/bale-debug.sh engine-events [on|off]  engine backend: no args = the switch; on logs every IMFMediaEngine event
#                                               but timeupdate/progress (engine: notify NAME(id) p1 p2 qpc, engine: error code
#                                               extended) for the open session and later ones; memory only, default off
#   scripts/bale-debug.sh goto "Unwatched#2"     setup only: focus the second matching control
#   scripts/bale-debug.sh targets               list controls goto can reach
#   scripts/bale-debug.sh tree                  the visible element tree with bounds
#   scripts/bale-debug.sh fault profiles        fail the next picker profile-list load once
#   scripts/bale-debug.sh fault search          fail the next title-search request once
#   scripts/bale-debug.sh fault catalog         fail the next Library Browse grid page load once (Clear filters / Retry then uses the server)
#   scripts/bale-debug.sh fault home            fail the next Home load once (quiet refresh keeps existing rows)
#   scripts/bale-debug.sh fault home-empty      return no rows on the next Home load once
#   scripts/bale-debug.sh fault requests        fail the next Requests hub load once
#   scripts/bale-debug.sh fault requests-empty  return no Requests rows on the next hub load once
#   scripts/bale-debug.sh fault request-detail  fail the next request-detail load once
#   scripts/bale-debug.sh fault playback        inject a decoder failure into the player (one replan, then error)
#   scripts/bale-debug.sh gpu-timing [on|off]   stage GPU time (event queries, total upper bound) for next playback; no args = status
#   scripts/bale-debug.sh tonemap-debug [noselftest,nostate,nostaged,gammachroma,fixedpeak,bilinearchroma,bayerdither]  bale_gpu tone-map debug switches for the next tone-map create (no args clears); gammachroma = pre-2026-11-22 math (gamma chroma, left siting, early clip); fixedpeak = config peak (1000 nits), not the stream's MaxCLL/mastering; bilinearchroma = bilinear input chroma, not Catmull-Rom; bayerdither = static 8x8 Bayer threshold for dithered NV12 output (the default before 2026-11-26), not rav1g's R2
#   scripts/bale-debug.sh tonemap-size [W H]   display-sized tone-map output (fork bale.38 + bale_gpu area downscale, aspect kept) for the next tone-map open; no args clears
#   scripts/bale-debug.sh memprobe cpu|d3d11|d3d12|mixed [step=100] [max=3400] [cpu=1000]
#                                               idle-only memory limit probe; MiB, step/max 1-4096, step<=max; GPU max>=128 (includes timing pair); cpu 0-4096, mixed only
#   scripts/bale-debug.sh tonemap-churn [N] [control]  bale_gpu-only tone map create/apply/destroy on fresh devices, N times (default 40); control skips the tone map
#   scripts/bale-debug.sh tonemap-bench [N]   bale_gpu stage GPU time per apply (GPU timestamps, private device): Bayer vs R2 NV12 dither, with a P010 control, at the 8-bit-display routes; N timed applies per arm (1-240, default 60); not in the player, gpu-timing off
# Connection previews use disposable fixtures: no network, passwords sent, vault or saved-list writes.
#   scripts/bale-debug.sh show login            preview phone Login (no live ticket)
#   scripts/bale-debug.sh show login expired    preview the session-expired Login notice
#   scripts/bale-debug.sh show login password   preview password fields, reveal and local validation/errors
#   scripts/bale-debug.sh show servers          preview Settings › Accounts (sign out / remove) on an in-memory list
#   scripts/bale-debug.sh show accounts         preview Change Account (servers + account rows) in memory
#   scripts/bale-debug.sh show server           preview manual server entry and advanced options
#   scripts/bale-debug.sh show server http-warning  preview Connect / Cancel origin consent
#   scripts/bale-debug.sh show server discovery  preview two nearby rows (no LAN browsing)
# Profile previews use a fresh in-memory household: Save/Delete never change real profiles or selection.
#   scripts/bale-debug.sh show profiles manage  preview Manage/Done and Add (primary PIN 1234)
#   scripts/bale-debug.sh show profile create   preview Create Profile over the fixture picker
#   scripts/bale-debug.sh show profile edit     preview Edit Profile and Delete over the fixture picker
#   scripts/bale-debug.sh show profile picture  preview Choose a picture over the fixture editor
#   scripts/bale-debug.sh show profile pin      preview the PIN pad over the fixture picker
#   scripts/bale-debug.sh show home             return from a disposable preview to the signed-in app
#   scripts/bale-debug.sh show requests sample  Requests page with built-in rows (no feed read; Cancel/Remove send nothing)
set -euo pipefail

# Keep metadata in files: many callers run curl in a command substitution or pipeline.
# Record one entry per invocation, even for usage/connection failures and multi-key commands.
command_args=("$@")
command_name="${1:-usage}"
command_started="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
command_log="${BALE_DEBUG_COMMAND_LOG:-${XDG_STATE_HOME:-$HOME/.local/state}/bale-debug/commands.log}"
command_tmp="$(mktemp -d)"
redact_log() {
  LC_ALL=C sed -E 's~[[:alpha:]][[:alnum:]+.-]*://[^[:space:]"<>]+~[redacted-url]~gI; s~(token|api[_-]?key|authorization|password|secret|grant)([=:]|%3[dD])[^[:space:],;]+~\1=[redacted]~gI; s/text=.*/text=[redacted]/I; s/[[:cntrl:]]/ /g'
}
finish_command_log() {
  local result=$? args='' argument safe first='' statuses=none
  trap - EXIT
  if [[ "$command_name" == type ]]; then
    args='type [redacted text]'
  else
    for argument in "${command_args[@]}"; do
      safe="$(printf '%s' "$argument" | redact_log)"
      [[ "$argument" == @* ]] && safe='@[file]'
      printf -v safe '%q' "$safe"
      args+="${args:+ }$safe"
    done
  fi
  [[ -f "$command_tmp/first" ]] && IFS= read -r first < "$command_tmp/first" || true
  if [[ -s "$command_tmp/statuses" ]]; then statuses="$(paste -sd, "$command_tmp/statuses")"; fi
  # A logging error must not change the command's result.
  (umask 077; mkdir -p -- "$(dirname -- "$command_log")"
    printf '%s\t%s\tHTTP=%s exit=%s\t%s\n' "$command_started" "$args" "$statuses" "$result" "$first" >> "$command_log") \
    || echo 'bale-debug: could not append command log' >&2
  rm -rf -- "$command_tmp"
  exit "$result"
}
trap finish_command_log EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
. "$(dirname "${BASH_SOURCE[0]}")/xbox-host.sh"
xbox_host_resolve || true   # a missing console is reported below, where a command needs it
PORTAL="https://${XBOX_HOST:-}:11443"
PORTAL_AUTH=()
[[ -n "${XBOX_USER:-}" ]] && PORTAL_AUTH=(--user "$XBOX_USER:${XBOX_PASS:-}")
# Device Portal (port 11443) answers even when Bale is gone or hung. Prints running|stopped|unreachable.
bale_process_state() {
  local processes
  processes="$(command curl -fsSk --max-time 6 "${PORTAL_AUTH[@]}" "$PORTAL/api/resourcemanager/processes" 2>/dev/null)" \
    || { echo unreachable; return; }
  if jq -e '[.Processes[]? | select((.ImageName // "" | ascii_downcase) == "bale.exe")] | length > 0' \
    <<<"$processes" >/dev/null 2>&1; then echo running; else echo stopped; fi
}
# Newest Bale crash dump as "<date> <file>", or nothing.
bale_latest_dump() {
  command curl -fsSk --max-time 6 "${PORTAL_AUTH[@]}" "$PORTAL/api/debug/dump/usermode/dumps" 2>/dev/null \
    | jq -r '[.CrashDumps[]? | select((.PackageFullName // "" | startswith("Bale.")) or (.FileName // "" | test("^Bale"; "i")))]
             | sort_by(.FileDateAsNumber // ((.FileDate // "") | try (strptime("%m/%d/%Y %I:%M:%S %p") | mktime) catch 0)) | last | select(. != null) | "\(.FileDate // "?") \(.FileName // "?")"' 2>/dev/null || true
}
# Explain a failed debug-port request: crashed/closed, hung or unreachable.
diagnose_debug_port() {
  local state dump
  state="$(bale_process_state)"
  case "$state" in
    stopped)
      dump="$(bale_latest_dump)"
      echo "bale-debug: Bale is not running (crashed or closed)${dump:+; newest crash dump: $dump}" >&2 ;;
    running) echo 'bale-debug: Bale is running but its debug port did not answer (hung, busy or suspended)' >&2 ;;
    *) echo 'bale-debug: the console is unreachable (Device Portal did not answer either)' >&2 ;;
  esac
}
# Run curl; for long requests, check every 5 s that Bale still runs and stop early if it is gone.
# The check runs beside curl, so a finished request returns at once (no polling delay).
run_watched_curl() {
  local max_time=0 i pid watcher result=0 gone
  for (( i = 1; i <= $#; i++ )); do
    if [[ "${!i}" == --max-time ]]; then local next=$((i + 1)); max_time="${!next%%.*}"; fi
  done
  if (( max_time < 20 )); then command curl "$@"; return; fi
  gone="$(mktemp -u "$command_tmp/gone.XXXXXX")"
  command curl "$@" & pid=$!
  (
    trap 'kill "$nap" 2>/dev/null; exit 0' TERM
    while :; do
      sleep 5 & nap=$!
      wait "$nap"
      if [[ "$(bale_process_state)" == stopped ]]; then
        : > "$gone"
        kill "$pid" 2>/dev/null || true
        exit 0
      fi
    done
  ) & watcher=$!
  wait "$pid" || result=$?
  kill "$watcher" 2>/dev/null || true
  wait "$watcher" 2>/dev/null || true
  if [[ -e "$gone" ]]; then
    echo 'bale-debug: stopped waiting: Bale is no longer running' >&2
    return 7
  fi
  return "$result"
}
curl() {
  local body code status result=0 first='' safe_first
  body="$(mktemp "$command_tmp/body.XXXXXX")"
  code="$(mktemp "$command_tmp/code.XXXXXX")"
  # Preserve failed response bodies too. The last output/write-out options belong to this wrapper.
  # The debug port is on the LAN: a closed app must fail in seconds, not after the OS's ~2 minute
  # TCP connect timeout (2026-12-01: a crashed Bale stalled a test run for minutes per command).
  local curl_args=(--connect-timeout 3) argument
  for argument in "$@"; do
    if [[ "$argument" == -fsS ]]; then curl_args+=(--fail-with-body -sS); else curl_args+=("$argument"); fi
  done
  run_watched_curl "${curl_args[@]}" --output "$body" --write-out '%{http_code}' > "$code" || result=$?
  status="$(cat "$code")"
  [[ "$status" =~ ^[0-9]{3}$ ]] || status=000
  printf '%s\n' "$status" >> "$command_tmp/statuses"
  if [[ ! -f "$command_tmp/first" ]]; then
    IFS= read -r first < "$body" || true
    safe_first="$(printf '%s' "$first" | redact_log)"
    printf '%s\n' "${safe_first:0:320}" > "$command_tmp/first"
  fi
  # 000 = no HTTP answer (refused, timed out or the watch stopped it): say why.
  if [[ "$status" == 000 && "$command_name" != log ]]; then diagnose_debug_port; fi
  case "$status" in
    404|408|409) printf 'bale-debug: %s failed (HTTP %s)\n' "$(printf '%s' "$command_name" | redact_log)" "$status" >&2 ;;
  esac
  cat "$body"
  rm -f -- "$body" "$code"
  return "$result"
}

[[ -n "${XBOX_HOST:-}" ]] || { xbox_host_help; exit 2; }
xbox_lock_check || exit 3
HOST="$XBOX_HOST"
BASE="http://$HOST:8790"

case "${1:-}" in
  log)
    since=0
    while true; do
      reply="$(curl -fsS --max-time 5 "$BASE/log?since=$since" || true)"
      if [[ -n "$reply" ]]; then
        since="$(head -n1 <<<"$reply")"
        tail -n +2 <<<"$reply" | sed '/^$/d'
      fi
      sleep 0.5
    done
    ;;
  press)
    shift
    for button in "$@"; do
      reply="$(curl -fsS -X POST "$BASE/press/$button")"
      echo "$button → $reply"
    done
    ;;
  key)
    shift
    for key in "$@"; do
      reply="$(curl -fsS -X POST "$BASE/key/$key")"
      echo "$key → $reply"
    done
    ;;
  type)
    shift
    curl -fsS -X POST -G "$BASE/type" --data-urlencode "text=$*"
    ;;
  alive)
    state="$(bale_process_state)"
    case "$state" in
      running)
        if command curl -fsS --max-time 5 -o /dev/null "$BASE/where" 2>/dev/null; then
          echo 'alive: Bale is running and its debug port answers'
        else
          echo 'hung: Bale is running but its debug port did not answer in 5 s (hung, busy or suspended)'; exit 1
        fi ;;
      stopped)
        dump="$(bale_latest_dump)"
        echo "stopped: Bale is not running${dump:+; newest crash dump: $dump}"; exit 1 ;;
      *) echo 'unreachable: Device Portal did not answer'; exit 1 ;;
    esac
    ;;
  focus) curl -fsS "$BASE/focus" ;;
  where) curl -fsS --max-time 5 "$BASE/where" ;;
  home)
    if [[ "$#" != 1 ]]; then echo 'usage: scripts/bale-debug.sh home' >&2; exit 2; fi
    curl --fail-with-body -sS --max-time 35 -X POST "$BASE/home"
    ;;
  navlog)
    if [[ "$#" -gt 2 || ! "${2-50}" =~ ^[0-9]{1,3}$ ]] || (( 10#${2-50} < 1 || 10#${2-50} > 200 )); then
      echo 'usage: scripts/bale-debug.sh navlog [N] (1–200, default 50)' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 -G "$BASE/navlog" --data-urlencode "n=${2-50}"
    ;;
  play-url)
    play_url_usage='usage: scripts/bale-debug.sh play-url <http(s)-file-url> [start=<seconds>] [sub=<ffmpeg-stream-index 0-65535>]'
    if [[ "$#" -lt 2 || "$#" -gt 4 ]] || ! [[ "$2" == http://* || "$2" == https://* ]]; then
      echo "$play_url_usage" >&2
      exit 2
    fi
    url_args=(--data-urlencode "url=$2")
    play_url_seen=
    for option in "${@:3}"; do
      name="${option%%=*}"
      if [[ " $play_url_seen " == *" $name "* ]] \
        || ! [[ "$option" =~ ^start=[0-9]+([.][0-9]+)?$ || ( "$option" =~ ^sub=[0-9]{1,5}$ && $((10#${option#sub=})) -le 65535 ) ]]; then
        echo "$play_url_usage" >&2
        exit 2
      fi
      play_url_seen+=" $name"
      url_args+=(--data-urlencode "$option")
    done
    curl --fail-with-body -sS --max-time 95 -X POST -G "$BASE/play-url" "${url_args[@]}" | redact_log
    ;;
  open|play)
    if [[ "$1" == play && "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 15 -X POST -G "$BASE/playback" --data-urlencode 'state=play'
    else
      navigation_usage='usage: scripts/bale-debug.sh open <content-id> [file=<fileId>] | play <content-id> [file=<fileId>] [start=<seconds>] (no args: resume the active player)'
      if [[ "$#" -lt 2 || ! "$2" =~ ^[a-zA-Z0-9_.-]{1,256}$ ]]; then
        echo "$navigation_usage" >&2; exit 2
      fi
      navigation_args=(--data-urlencode "id=$2")
      declare -A navigation_seen=()
      for option in "${@:3}"; do
        name="${option%%=*}"
        value="${option#*=}"
        if [[ -z "$name" ]] || [[ -n "${navigation_seen[$name]:-}" ]] || ! {
          [[ "$name" == file && "$option" == file=* && "$value" =~ ^[a-zA-Z0-9_.-]{1,256}$ ]] \
          || [[ "$1" == play && "$name" == start && "$option" == start=* && "$value" =~ ^[0-9]+([.][0-9]+)?$ ]]
        }; then
          echo "$navigation_usage" >&2; exit 2
        fi
        navigation_seen[$name]=true
        navigation_args+=(--data-urlencode "$option")
      done
      navigation_timeout=35
      [[ "$1" == play ]] && navigation_timeout=95
      curl --fail-with-body -sS --max-time "$navigation_timeout" -X POST -G "$BASE/$1" "${navigation_args[@]}"
    fi
    ;;
  stats)
    if [[ "$#" != 1 ]]; then
      echo 'usage: scripts/bale-debug.sh stats' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/stats"
    ;;
  threads)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^([1-9]|[12][0-9]|30)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh threads [1-30 seconds, default 10]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 40 -G "$BASE/threads" ${2:+--data-urlencode "seconds=$2"}
    ;;
  frame-trace)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && "$2" != reset ) ]]; then
      echo 'usage: scripts/bale-debug.sh frame-trace [reset]' >&2
      exit 2
    fi
    if [[ "${2-}" == reset ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/frame-trace" --data-urlencode "action=reset"
    else
      curl --fail-with-body -sS --max-time 5 "$BASE/frame-trace"
    fi
    ;;
  stats-rows)
    stats_rows_action="${2-list}"
    valid_stats_rows=false
    case "$stats_rows_action" in
      list|reset) [[ "$#" -le 2 ]] && valid_stats_rows=true ;;
      hide|show|only)
        if [[ "$#" == 3 && "$3" != *[[:cntrl:]]* && ! "$3" =~ (^|,)[[:space:]]*(,|$) ]]; then
          valid_stats_rows=true
        fi
        ;;
    esac
    if [[ "$valid_stats_rows" != true ]]; then
      echo 'usage: scripts/bale-debug.sh stats-rows [list|hide <labels>|show <labels>|only <labels>|reset] (one non-empty comma-separated argument)' >&2
      exit 2
    fi
    if [[ "$stats_rows_action" == list ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/stats-rows"
    elif [[ "$stats_rows_action" == reset ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/stats-rows" --data-urlencode "action=reset"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/stats-rows" \
        --data-urlencode "action=$stats_rows_action" --data-urlencode "labels=$3"
    fi
    ;;
  caps) curl -fsS --max-time 18 -G "$BASE/caps" ${2:+--data-urlencode "only=$2"} ;;
  audio-probe)
    if [[ "$#" -ne 1 ]]; then
      echo 'usage: scripts/bale-debug.sh audio-probe' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 15 "$BASE/audio-probe"
    ;;
  dts-probe)
    if [[ "$#" -lt 2 ]]; then
      echo 'usage: scripts/bale-debug.sh dts-probe <core-url|-> [clip-url...]' >&2
      exit 2
    fi
    dts_core="$2"
    shift 2
    dts_clips=$(IFS=,; echo "$*")
    dts_query=()
    [[ "$dts_core" != - ]] && dts_query+=(--data-urlencode "core=$dts_core")
    [[ -n "$dts_clips" ]] && dts_query+=(--data-urlencode "clips=$dts_clips")
    curl --fail-with-body -sS --max-time 120 -G "$BASE/dts-probe" "${dts_query[@]}"
    ;;
  audio-tap)
    audio_tap_usage() {
      echo 'usage: scripts/bale-debug.sh audio-tap {pre|post} <seconds 1-30> <out-prefix>' >&2
      echo '       scripts/bale-debug.sh audio-tap [status]' >&2
      echo '       scripts/bale-debug.sh audio-tap effect {on|off}' >&2
      exit 2
    }
    if [[ "$#" -eq 1 || ( "$#" -eq 2 && "$2" == status ) ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/audio-tap"
    elif [[ "$#" -eq 3 && "$2" == effect && "$3" =~ ^(on|off)$ ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/audio-tap" --data-urlencode "effect=$3"
    elif [[ "$#" -eq 4 && "$2" =~ ^(pre|post)$ && "$3" =~ ^([1-9]|[12][0-9]|30)$ && -n "$4" ]]; then
      audio_tap_point=$2
      audio_tap_seconds=$3
      audio_tap_prefix=$4
      curl --fail-with-body -sS --max-time 10 -G "$BASE/audio-tap" --data-urlencode "point=$audio_tap_point" \
        --data-urlencode 'action=arm' --data-urlencode "seconds=$audio_tap_seconds" > /dev/null || exit 1
      # The capture ends by itself when full; an idle point (nothing playing) stays armed until the deadline.
      audio_tap_deadline=$(( SECONDS + audio_tap_seconds + 5 ))
      while (( SECONDS < audio_tap_deadline )); do
        audio_tap_state="$(curl --fail-with-body -sS --max-time 5 -G "$BASE/audio-tap" --data-urlencode "point=$audio_tap_point" \
          --data-urlencode 'action=state')" || exit 1
        [[ "$audio_tap_state" == *'"armed":0'* ]] && break
        sleep 1
      done
      audio_tap_failed=0
      if ! curl --fail-with-body -sS --max-time 15 -G "$BASE/audio-tap" --data-urlencode "point=$audio_tap_point" \
        --data-urlencode 'action=take' --data-urlencode 'part=log' > "$audio_tap_prefix.json"; then
        cat "$audio_tap_prefix.json" >&2; rm -f -- "$audio_tap_prefix.json"; audio_tap_failed=1
      fi
      # Up to ~46 MB (30 s of 7.1 float at 48 kHz) over the LAN.
      if ! curl --fail-with-body -sS --max-time 120 -G "$BASE/audio-tap" --data-urlencode "point=$audio_tap_point" \
        --data-urlencode 'action=take' --data-urlencode 'part=wav' > "$audio_tap_prefix.wav"; then
        cat "$audio_tap_prefix.wav" >&2; rm -f -- "$audio_tap_prefix.wav"; audio_tap_failed=1
      fi
      audio_tap_final="$(curl --fail-with-body -sS --max-time 5 -G "$BASE/audio-tap" --data-urlencode "point=$audio_tap_point" \
        --data-urlencode 'action=state')" || true
      curl --fail-with-body -sS --max-time 5 -G "$BASE/audio-tap" --data-urlencode "point=$audio_tap_point" \
        --data-urlencode 'action=disarm' > /dev/null || audio_tap_failed=1
      printf '%s\n' "$audio_tap_final"
      [[ -f "$audio_tap_prefix.wav" ]] && echo "wrote $audio_tap_prefix.wav"
      [[ -f "$audio_tap_prefix.json" ]] && echo "wrote $audio_tap_prefix.json"
      exit "$audio_tap_failed"
    else
      audio_tap_usage
    fi
    ;;
  audio-out-test)
    audio_out_usage() {
      echo 'usage: scripts/bale-debug.sh audio-out-test [seconds 1-30, default 5] [freq 20-20000 Hz, default 440] [channels=2|6|8] [uisounds=off]' >&2
      echo '       scripts/bale-debug.sh audio-out-test variants [uisounds=off]' >&2
      exit 2
    }
    shift
    audio_out_query=()
    if [[ "${1-}" == variants ]]; then
      shift
      audio_out_query+=(--data-urlencode "variants=1")
      # One activation and a 150 ms pause per row (about 12 s); a 2 s activation timeout stops the run.
      audio_out_max=60
      audio_out_keys='uisounds'
    else
      audio_out_seconds=5
      if [[ "${1-}" =~ ^[0-9]+$ ]]; then
        [[ "$1" =~ ^([1-9]|[12][0-9]|30)$ ]] || audio_out_usage
        audio_out_seconds=$1
        audio_out_query+=(--data-urlencode "seconds=$1")
        shift
        if [[ "${1-}" =~ ^[0-9]+$ ]]; then
          { [[ "$1" =~ ^[1-9][0-9]{1,4}$ ]] && (( $1 >= 20 && $1 <= 20000 )); } || audio_out_usage
          audio_out_query+=(--data-urlencode "tone=$1")
          shift
        fi
      fi
      # Up to ~12 s to open the device (with the offload fallbacks) and ~3 s to close it around the tone.
      audio_out_max=$(( audio_out_seconds + 30 ))
      audio_out_keys='channels uisounds'
    fi
    audio_out_seen=' '
    for audio_out_arg in "$@"; do
      audio_out_key=${audio_out_arg%%=*}
      [[ " $audio_out_keys " == *" $audio_out_key "* && "$audio_out_seen" != *" $audio_out_key "* ]] || audio_out_usage
      audio_out_seen+="$audio_out_key "
      case "$audio_out_arg" in
        channels=2|channels=6|channels=8|uisounds=off) audio_out_query+=(--data-urlencode "$audio_out_arg") ;;
        *) audio_out_usage ;;
      esac
    done
    curl --fail-with-body -sS --max-time "$audio_out_max" -G "$BASE/audio-out-test" ${audio_out_query[@]+"${audio_out_query[@]}"}
    ;;
  ffmpeg)
    if [[ "$#" != 2 || ! "${2:-}" =~ ^(policy|direct|off)$ ]]; then
      echo 'usage: scripts/bale-debug.sh ffmpeg {policy|direct|off}' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/ffmpeg" --data-urlencode "mode=$2"
    ;;
  delivery)
    if [[ "$#" -gt 2 || ! "${2-auto}" =~ ^(hls|progressive|auto)$ ]]; then
      echo 'usage: scripts/bale-debug.sh delivery [hls|progressive|auto]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/delivery"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/delivery" --data-urlencode "mode=$2"
    fi
    ;;
  ffmpeg-tune)
    shift
    ffmpeg_tune_args=()
    declare -A ffmpeg_tune_seen=()
    for option in "$@"; do
      name="${option%%=*}"
      value="${option#*=}"
      valid_tuning=false
      case "$option" in
        tonemap=*) [[ "$value" =~ ^(off|bt2390|hable|default)$ ]] && valid_tuning=true ;;
        decoder=*) [[ "$value" =~ ^(auto|system|software|default)$ ]] && valid_tuning=true ;;
        readahead=*|hdr=*|colorinfo=*|fastseek=*|swfallback=*|d3d12probe=*|switchinplace=*) [[ "$value" =~ ^(on|off|default)$ ]] && valid_tuning=true ;;
        demux=*) [[ "$value" =~ ^(play|shadow|packets|off|default)$ ]] && valid_tuning=true ;;
        pcmtype=*|truehd=*|flac=*|swr=*|opus=*|vorbis=*|dvdsub=*|dvbsub=*|codecpar=*|dolbysys=*|dolbyreopen=*|alac=*|mp2=*|pcm=*) [[ "$value" =~ ^(on|off|default)$ ]] && valid_tuning=true ;;
        dolbytype=*) [[ "$value" =~ ^(1|2|off|default)$ ]] && valid_tuning=true ;;
        pool=*) [[ "$value" =~ ^(stream|ffmpeg|default)$ ]] && valid_tuning=true ;;
        white=*) [[ "$value" == default || "$value" =~ ^0*([89][0-9]|[1-3][0-9][0-9]|400)$ ]] && valid_tuning=true ;;
        readsize=*)
          if [[ "$value" == default ]] || { [[ "$value" =~ ^[0-9]{1,7}$ ]] && (( 10#$value >= 16384 && 10#$value <= 1048576 )); }; then valid_tuning=true; fi
          ;;
        prefetch=*)
          if [[ "$value" == default ]] || { [[ "$value" =~ ^[0-9]{1,7}$ ]] && (( 10#$value >= 2 && 10#$value <= 16 )); }; then valid_tuning=true; fi
          ;;
        buffer=*)
          if [[ "$value" == default ]] || { [[ "$value" =~ ^[0-9]{1,7}$ ]] && (( 10#$value <= 5000 )); }; then valid_tuning=true; fi
          ;;
        ahead=*|delay=*) [[ "$value" == default || "$value" =~ ^0*([0-9]|[1-5][0-9]|6[0-4])$ ]] && valid_tuning=true ;;
        prio=*) [[ "$value" == default || "$value" =~ ^0*[0-2]$ ]] && valid_tuning=true ;;
        maxres=*) [[ "$value" == default || "$value" =~ ^0*[01]$ ]] && valid_tuning=true ;;
        dpb=*|threads=*) [[ "$value" == default || "$value" =~ ^0*([0-9]|1[0-6])$ ]] && valid_tuning=true ;;
        startstack=*) [[ "$value" == default || "$value" =~ ^0*([0-9]|[1-5][0-9]|6[0-4])$ ]] && valid_tuning=true ;;
        grain=*) [[ "$value" =~ ^(dav1d|d3d11|off|on|default)$ ]] && valid_tuning=true ;;
      esac
      if [[ "$valid_tuning" != true ]] || [[ -n "${ffmpeg_tune_seen[$name]:-}" ]]; then
        echo 'usage: scripts/bale-debug.sh ffmpeg-tune [decoder=auto|system|software|default] [tonemap=off|bt2390|hable|default] [colorinfo=on|off|default] [readahead=on|off|default] [readsize=16384..1048576|default] [prefetch=2..16|default] [buffer=0..5000|default] [ahead=0..64|default] [delay=0..64|default] [prio=0..2|default] [maxres=0|1|default] [dpb=0..16|default] (system video only, 0=unset) [hdr=on|off|default] (default=Automatic) [fastseek=on|off|default] [pool=stream|ffmpeg|default] [white=80..400|default] (tone-map SDR white, nits) [grain=dav1d|d3d11|off|on|default] (software video only) [threads=0..16|default] (software video decoder threads; 0=logical CPUs) [swfallback=on|off|default] [d3d12probe=on|off|default] (wrapper bale.82+ D3D12 decode support log) [switchinplace=on|off|default] (off = no in-place audio switch; on/default = release) [pcmtype=on|off|default] [dolbytype=1|2|off|default] [truehd=on|off|default] [flac=on|off|default] [swr=on|off|default] [opus=on|off|default] [vorbis=on|off|default] [dvdsub=on|off|default] [dvbsub=on|off|default] [codecpar=on|off|default] [dolbysys=on|off|default] [demux=play|shadow|packets|off|default] [dolbyreopen=on|off|default] [startstack=0..64|default] [alac=on|off|default] [mp2=on|off|default] [pcm=on|off|default]; any order, no duplicates; no args = status; default restores release settings' >&2
        echo 'software fallback: swfallback=on decodes H.264/HEVC/VP9 past the console hardware decoder in FFmpeg software, also outside the release envelope (the claimed envelopes; 4:2:2/4:4:4 up to 30 fps; off=default), through the console stage when the route takes one; decoder=software implies it without the stage' >&2
        echo 'SDR white override: white=80..400 nits for the console tone map (stage and rav1g display pass), wrapper 2.1.0-bale.77+; wins over Settings SDR Brightness; white=default returns to the setting' >&2
        echo 'colour info override: compressed system-video colour/HDR metadata, wrapper 2.1.0-bale.26+; no decoder override required; default removes the key' >&2
        echo 'tone map override: requires decoder=auto in the same tuning and wrapper 2.1.0-bale.25+; older packages reject it without changing tuning; default removes the key' >&2
        echo 'decoder override: debug-only, next FFmpeg route only (ffmpeg direct forces it outside HLS); auto=FFmpeg d3d11va or software fallback, system=system decoder, software=FFmpeg software, default=production choice; auto keeps upstream software/decode-ahead defaults' >&2
        echo 'software video defaults: ahead=16, buffer=1000 ms, delay unset; above 1080p (width >1920 or height >1080) ahead=8, buffer=500 ms, delay=6; prio unset (0=off, 1=above normal, 2=highest); system video defaults: maxres/dpb unset' >&2
        echo 'software AV1 uses D3D11 CPU output and GPU grain; grain=default is GPU, on/dav1d: dav1d, off: export-only' >&2
        exit 2
      fi
      ffmpeg_tune_seen[$name]=true
      ffmpeg_tune_args+=(--data-urlencode "$option")
    done
    if (( $# == 0 )); then
      curl --fail-with-body -sS --max-time 5 "$BASE/ffmpeg-tune"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/ffmpeg-tune" "${ffmpeg_tune_args[@]}"
    fi
    ;;
  asstest)
    if [[ "$#" -eq 1 ]]; then
      curl --fail-with-body -sS --max-time 120 "$BASE/asstest"
    elif [[ "$#" -eq 3 && "$2" =~ ^[0-9]+$ ]]; then
      curl --fail-with-body -sS --max-time 120 "$BASE/asstest?png=$2" | base64 -d > "$3"
      echo "wrote $3"
    else
      echo 'usage: scripts/bale-debug.sh asstest [<ms> <out.png>]' >&2
      exit 2
    fi
    ;;
  rust)
    if [[ "$#" -ne 1 ]]; then
      echo 'usage: scripts/bale-debug.sh rust' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 120 "$BASE/rust"
    ;;
  layout)
    layout_usage='usage: scripts/bale-debug.sh layout [margin=tvos|48] [text=tvos|floor|default] [detail-scrim=default|art] [bottom-hint=glow|ghost|off] | layout reset'
    if [[ "$#" -eq 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/layout"
    elif [[ "$#" -eq 2 && ( "$2" == reset || "$2" == reset=1 ) ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/layout" --data-urlencode 'reset=1'
    else
      layout_args=()
      declare -A layout_seen=()
      for option in "${@:2}"; do
        name=${option%%=*}
        if [[ ! "$option" =~ ^(margin=(tvos|48)|text=(tvos|floor|default)|detail-scrim=(default|art)|bottom-hint=(glow|ghost|off))$ || -n "${layout_seen[$name]+seen}" ]]; then
          echo "$layout_usage" >&2
          exit 2
        fi
        layout_seen[$name]=1
        layout_args+=(--data-urlencode "$option")
      done
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/layout" "${layout_args[@]}"
    fi
    ;;
  overlays)
    if [[ $# -ne 1 ]]; then
      echo 'usage: scripts/bale-debug.sh overlays' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/overlays"
    ;;
  layout-check)
    layout_check_usage='usage: scripts/bale-debug.sh layout-check [page=auto|home|library|foryou|detail-movie|detail-series|grid] [tolerance=0..4]'
    layout_check_args=()
    declare -A layout_check_seen=()
    for option in "${@:2}"; do
      name=${option%%=*}
      if [[ ! "$option" =~ ^(page=(auto|home|library|foryou|detail-movie|detail-series|grid)|tolerance=([0-3](\.[0-9]{1,3})?|4(\.0{1,3})?))$ || -n "${layout_check_seen[$name]+seen}" ]]; then
        echo "$layout_check_usage" >&2
        exit 2
      fi
      layout_check_seen[$name]=1
      layout_check_args+=(--data-urlencode "$option")
    done
    layout_check_status=0
    layout_check_out="$(curl --fail-with-body -sS --max-time 10 -G "$BASE/layout-check" "${layout_check_args[@]}")" \
      || layout_check_status=$?
    printf '%s\n' "$layout_check_out"
    (( layout_check_status == 0 )) || exit "$layout_check_status"
    [[ "$(tail -n 1 <<<"$layout_check_out")" == 'result: PASS'* ]] || exit 1
    ;;
  scroll-row)
    scroll_row_usage='usage: scripts/bale-debug.sh scroll-row [offset=-4..4|slow=1..60|reset]'
    if [[ $# -eq 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/scroll-row"
    elif [[ $# -eq 2 && "$2" == reset ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/scroll-row" --data-urlencode "action=reset"
    elif [[ $# -eq 2 && "$2" =~ ^(offset=-?[0-9]+(\.[0-9]+)?|slow=[0-9]+(\.[0-9]+)?)$ ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/scroll-row" --data-urlencode "$2"
    else
      echo "$scroll_row_usage" >&2
      exit 2
    fi
    ;;
  image-cache)
    if [[ $# -eq 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/image-cache"
    elif [[ $# -eq 2 && ( "$2" == on || "$2" == off ) ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/image-cache" --data-urlencode "mode=$2"
    else
      echo 'usage: scripts/bale-debug.sh image-cache [on|off]' >&2
      exit 2
    fi
    ;;
  artwork-loads)
    if [[ $# -ne 1 ]]; then
      echo 'usage: scripts/bale-debug.sh artwork-loads' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/artwork-loads"
    ;;
  focus-memory)
    if [[ $# -ne 1 ]]; then
      echo 'usage: scripts/bale-debug.sh focus-memory' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/focus-memory"
    ;;
  reentry)
    reentry_usage='usage: scripts/bale-debug.sh reentry [reset|<name>=on|off ...]; names: read apply notify art-reuse watch marquee shadows fade overlap focus rail residency shell-cache home-tree playback-teardown'
    if [[ "$#" -eq 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/reentry"
    elif [[ "$#" -eq 2 && "$2" == reset ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/reentry" --data-urlencode 'reset=1'
    else
      reentry_args=()
      declare -A reentry_seen=()
      for reentry_arg in "${@:2}"; do
        if [[ ! "$reentry_arg" =~ ^(read|apply|notify|art-reuse|watch|marquee|shadows|fade|overlap|focus|rail|residency|shell-cache|home-tree|playback-teardown)=(on|off)$ ]]; then
          echo "$reentry_usage" >&2; exit 2
        fi
        reentry_name=${reentry_arg%%=*}
        if [[ -n "${reentry_seen[$reentry_name]+seen}" ]]; then
          echo "$reentry_usage" >&2; exit 2
        fi
        reentry_seen[$reentry_name]=1
        reentry_args+=(--data-urlencode "$reentry_arg")
      done
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/reentry" "${reentry_args[@]}"
    fi
    ;;
  mem)
    mem_usage='usage: scripts/bale-debug.sh mem [gc|peaks-reset] | mem pressure [<MiB>|gpu <MiB>|release] (MiB 1-4096)'
    # mem pressure sends the forms DebugMemoryPressureRequest takes: cpu or gpu = 1..4096 (no leading zero), or action=release.
    mem_mib='^[1-9][0-9]{0,3}$'
    if [[ "$#" -eq 2 && "$2" == pressure ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/mem-pressure"
    elif [[ "$#" -eq 3 && "$2" == pressure && "$3" == release ]]; then
      curl --fail-with-body -sS --max-time 30 -X POST -G "$BASE/mem-pressure" --data-urlencode 'action=release'
    elif [[ "$#" -eq 3 && "$2" == pressure && "$3" =~ $mem_mib ]] && (( $3 <= 4096 )); then
      curl --fail-with-body -sS --max-time 120 -X POST -G "$BASE/mem-pressure" --data-urlencode "cpu=$3"
    elif [[ "$#" -eq 4 && "$2" == pressure && "$3" == gpu && "$4" =~ $mem_mib ]] && (( $4 <= 4096 )); then
      curl --fail-with-body -sS --max-time 120 -X POST -G "$BASE/mem-pressure" --data-urlencode "gpu=$4"
    elif [[ "$#" -gt 2 || ( "$#" -eq 2 && "$2" != gc && "$2" != peaks-reset ) ]]; then
      echo "$mem_usage" >&2
      exit 2
    elif [[ "${2-}" == gc ]]; then
      curl --fail-with-body -sS --max-time 60 "$BASE/mem?gc=1"
    elif [[ "${2-}" == peaks-reset ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/mem" --data-urlencode 'action=peaks-reset'
    else
      curl --fail-with-body -sS --max-time 5 "$BASE/mem"
    fi
    ;;
  net)
    # Socket receive buffer for Bale's own connections; saved, applies at the next launch.
    if [[ -n "${2-}" ]]; then curl --fail-with-body -sS --max-time 5 -G "$BASE/net" --data-urlencode "${2}"
    else curl --fail-with-body -sS --max-time 5 "$BASE/net"; fi
    ;;
  speed)
    # Connection speed test (silo connection_speed_v1): no args = state; check = read + due quick test;
    # test = Test speed (accurate, ~10 s, manual result).
    case "${2-}" in
      "") curl --fail-with-body -sS --max-time 10 "$BASE/speed" ;;
      check|test) curl --fail-with-body -sS --max-time 40 -X POST "$BASE/speed?mode=$2" ;;
      *) echo 'usage: scripts/bale-debug.sh speed [check|test]' >&2; exit 2 ;;
    esac
    ;;
  buffering)
    # Buffering quality: no args = controller state; stall [ms] = a network wait injected into the controller,
    # ended after ms (detection bypassed; the trigger, replan, pill and plan_summary are real).
    case "${2-}" in
      "") curl --fail-with-body -sS --max-time 5 "$BASE/buffering" ;;
      stall) curl --fail-with-body -sS --max-time 5 -X POST "$BASE/buffering?action=stall&ms=${3-8000}" ;;
      *) echo 'usage: scripts/bale-debug.sh buffering [stall [ms]]' >&2; exit 2 ;;
    esac
    ;;
  rusthttp)
    curl --fail-with-body -sS --max-time 40 -X POST "$BASE/rusthttp" ;;
  fetchbench)
    curl --fail-with-body -sS --max-time 300 -X POST "$BASE/fetchbench?blocks=${2-48}" ;;
  rust-home)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(close|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-home [close|stats]' >&2
      exit 2
    fi
    if [[ "${2-}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-home"
    else
      curl --fail-with-body -sS --max-time 20 -X POST "$BASE/rust-home?action=${2-open}"
    fi
    ;;
  rust-grid)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-grid [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-grid"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-grid?mode=$2"
    fi
    ;;
  rust-ui)
    if [[ "$#" -lt 2 || "$#" -gt 3 || "$2" != trueline ]]; then
      echo 'usage: scripts/bale-debug.sh rust-ui trueline [out.json]' >&2
      exit 2
    fi
    if [[ "$#" -eq 3 ]]; then
      curl --fail-with-body -sS --max-time 5 -o "$3" "$BASE/rust-ui-trueline" && echo "saved $3"
    else
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-ui-trueline"
    fi
    ;;
  rust-detail)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-detail [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-detail"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-detail?mode=$2"
    fi
    ;;
  rust-search)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-search [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-search"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-search?mode=$2"
    fi
    ;;
  rust-calendar)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-calendar [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-calendar"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-calendar?mode=$2"
    fi
    ;;
  rust-dialogs)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-dialogs [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-dialogs"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-dialogs?mode=$2"
    fi
    ;;
  rust-shell)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats|fail-on|fail-off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-shell [stats|fail-on|fail-off]' >&2
      exit 2
    fi
    case "${2-stats}" in
      stats) curl --fail-with-body -sS --max-time 5 "$BASE/rust-shell" ;;
      *) curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-shell?fail=${2#fail-}" ;;
    esac
    ;;
  rust-pages)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats|fail-on|fail-off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-pages [stats|fail-on|fail-off]' >&2
      exit 2
    fi
    case "${2-stats}" in
      stats) curl --fail-with-body -sS --max-time 5 "$BASE/rust-pages" ;;
      *) curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-pages?fail=${2#fail-}" ;;
    esac
    ;;
  rust-home-sections)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-home-sections [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-home-sections"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-home-sections?mode=$2"
    fi
    ;;
  rust-requests)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-requests [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-requests"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-requests?mode=$2"
    fi
    ;;
  rust-player)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-player [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-player"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-player?mode=$2"
    fi
    ;;
  rust-profile-editor)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-profile-editor [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-profile-editor"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-profile-editor?mode=$2"
    fi
    ;;
  rust-signin)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-signin [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-signin"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-signin?mode=$2"
    fi
    ;;
  rust-profiles)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-profiles [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-profiles"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-profiles?mode=$2"
    fi
    ;;
  rust-settings)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-settings [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-settings"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-settings?mode=$2"
    fi
    ;;
  rust-person)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-person [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-person"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-person?mode=$2"
    fi
    ;;
  rust-landing)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-landing [on|off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-landing"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-landing?mode=$2"
    fi
    ;;
  gc)
    value="${3-}"
    if [[ "$#" != 1 && ( "$#" != 3 || "${2-}" != latency || ! "$value" =~ ^(batch|interactive|sustained|default)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh gc [latency <batch|interactive|sustained|default>]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/gc"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/gc?latency=$value"
    fi
    ;;
  frame-delivery)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(native|managed|off|on)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh frame-delivery [native|managed|off]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/frame-delivery"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/frame-delivery" --data-urlencode "mode=$2"
    fi
    ;;
  frame-log)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh frame-log [on|off]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/frame-log"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/frame-log" --data-urlencode "mode=$2"
    fi
    ;;
  start-budget)
    shift
    args=()
    for arg in "$@"; do
      if [[ ! "$arg" =~ ^(seconds=([0-9]+|default)|hang=(none|open|ready))$ ]]; then
        echo 'usage: scripts/bale-debug.sh start-budget [seconds=1..120|default] [hang=none|open|ready]' >&2
        exit 2
      fi
      args+=(--data-urlencode "$arg")
    done
    if [[ "${#args[@]}" == 0 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/start-budget"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/start-budget" "${args[@]}"
    fi
    ;;
  seek-watchdog)
    shift
    args=()
    for arg in "$@"; do
      if [[ ! "$arg" =~ ^(seconds=([0-9]+|default)|hang=(none|once))$ ]]; then
        echo 'usage: scripts/bale-debug.sh seek-watchdog [seconds=1..120|default] [hang=none|once]' >&2
        exit 2
      fi
      args+=(--data-urlencode "$arg")
    done
    if [[ "${#args[@]}" == 0 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/seek-watchdog"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/seek-watchdog" "${args[@]}"
    fi
    ;;
  media-fault)
    shift
    args=()
    for arg in "$@"; do
      if [[ ! "$arg" =~ ^(outage=[0-9]{1,3}|empty-tail=[0-9]{1,2})$ ]]; then
        echo 'usage: scripts/bale-debug.sh media-fault [outage=0..600] [empty-tail=0..20]' >&2
        exit 2
      fi
      args+=(--data-urlencode "$arg")
    done
    if [[ "${#args[@]}" == 0 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/media-fault"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/media-fault" "${args[@]}"
    fi
    ;;
  player-backend)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(mediaplayer|engine)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh player-backend [mediaplayer|engine]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/player-backend"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/player-backend" --data-urlencode "mode=$2"
    fi
    ;;
  engine-target)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(auto|default|bgra|rgb10|fp16)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh engine-target [auto|bgra|rgb10|fp16]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/engine-target"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/engine-target" --data-urlencode "mode=$2"
    fi
    ;;
  output-depth)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(display|source)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh output-depth [display|source]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/output-depth"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/output-depth" --data-urlencode "mode=$2"
    fi
    ;;
  av1-decoder)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(dav1d|rav1g)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh av1-decoder [dav1d|rav1g]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/av1-decoder"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/av1-decoder" --data-urlencode "mode=$2"
    fi
    ;;
  rav1g-tune)
    shift
    if [[ "$#" == 0 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rav1g-tune"
    else
      args=()
      for kv in "$@"; do
        [[ "$kv" =~ ^(inflight|perf|parse|outtex|images|display|flush)=[a-z0-9]+$ ]] || { echo 'usage: scripts/bale-debug.sh rav1g-tune [inflight=1-8|default] [perf=on|frames|off|default] [parse=1|2|default] [outtex=0-64|default] [images=0-16|default] [display=on|off|default] [flush=on|off|default]' >&2; exit 2; }
        args+=(--data-urlencode "$kv")
      done
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/rav1g-tune" "${args[@]}"
    fi
    ;;
  stream-adapter)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(pooled|builtin|rust)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh stream-adapter [pooled|builtin|rust]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/stream-adapter"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/stream-adapter" --data-urlencode "mode=$2"
    fi
    ;;
  present-engine)
    if [[ "$#" -gt 3 || ( "$#" -ge 2 && ! "$2" =~ ^([0-9]|[1-9][0-9]|1[01][0-9]|120)$ ) || ( "$#" -eq 3 && ! "$3" =~ ^(present|frames|player)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh present-engine [0-120] [present|frames|player]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/present-engine"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/present-engine" --data-urlencode "seconds=$2" --data-urlencode "mode=${3:-present}"
    fi
    ;;
  av1-claim)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(1080|2160|2160-dav1d)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh av1-claim [1080|2160|2160-dav1d]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/av1-claim"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/av1-claim" --data-urlencode "height=$2"
    fi
    ;;
  network-limits)
    if (( $# > 2 )) || [[ ${2:-status} != @(on|off|default|status) ]]; then
      echo 'usage: scripts/bale-debug.sh network-limits [on|off|default|status]' >&2
      exit 2
    fi
    if [[ ${2:-status} == status ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/network-limits"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/network-limits" --data-urlencode "mode=$2"
    fi
    ;;
  display-match)
    if [[ "$#" -gt 2 || ! "${2-status}" =~ ^(on|off|status)$ ]]; then
      echo 'usage: scripts/bale-debug.sh display-match [on|off|status]' >&2
      exit 2
    fi
    if [[ "${2-status}" == status ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/display-match"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/display-match" --data-urlencode "mode=$2"
    fi
    ;;
  idle-test)
    if [[ "$#" -gt 2 || ! "${2-status}" =~ ^(display-pulse|smtc-playing|smtc-stopped|status)$ ]]; then
      echo 'usage: scripts/bale-debug.sh idle-test [display-pulse|smtc-playing|smtc-stopped|status]' >&2
      exit 2
    fi
    if [[ "${2-status}" == status ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/idle-test"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/idle-test" --data-urlencode "action=$2"
    fi
    ;;
  webview-test)
    if [[ "$#" -gt 2 || ! "${2-status}" =~ ^(open-video|open-blank|close|status)$ ]]; then
      echo 'usage: scripts/bale-debug.sh webview-test [open-video|open-blank|close|status]' >&2
      exit 2
    fi
    if [[ "${2-status}" == status ]]; then
      curl --fail-with-body -sS --max-time 10 "$BASE/webview-test"
    else
      curl --fail-with-body -sS --max-time 30 -X POST -G "$BASE/webview-test" --data-urlencode "action=$2"
    fi
    ;;
  hdr)
    if [[ "$#" != 2 || ! "${2:-}" =~ ^(pretend|off|status)$ ]]; then
      echo 'usage: scripts/bale-debug.sh hdr {pretend|off|status}' >&2
      exit 2
    fi
    if [[ "$2" == status ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/hdr"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/hdr" --data-urlencode "mode=$2"
    fi
    ;;
  pause|toggle)
    if [[ "$#" != 1 ]]; then
      echo 'usage: scripts/bale-debug.sh {play|pause|toggle}' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 15 -X POST -G "$BASE/playback" --data-urlencode "state=$1"
    ;;
  seek)
    if [[ "$#" -lt 2 || "$#" -gt 3 || ! "${2:-}" =~ ^[0-9]+([.][0-9]+)?$ || ( "$#" == 3 && "$3" != pause ) ]]; then
      echo 'usage: scripts/bale-debug.sh seek <non-negative-seconds> [pause] (may reanchor HLS outside its mounted window)' >&2
      exit 2
    fi
    seek_pause=false
    if [[ "${3:-}" == pause ]]; then seek_pause=true; fi
    curl --fail-with-body -sS --max-time 45 -X POST -G "$BASE/seek" \
      --data-urlencode "seconds=$2" --data-urlencode "pause=$seek_pause"
    ;;
  subtest)
    if [[ "$#" -lt 2 || "$#" -gt 6 || ! "${3:-native}" =~ ^(native|ffmpeg)$ || ! "${4:-31}" =~ ^([1-9]|[1-9][0-9]|1[01][0-9]|120)$
          || ! "${BALE_SUBTEST_SHOW:-0}" =~ ^([0-9]|[12][0-9]|3[01])$ ]]; then
      echo 'usage: [BALE_SUBTEST_SHOW=<track 0–31>] scripts/bale-debug.sh subtest <http(s)-url> [native|ffmpeg] [seconds 1–120, default 31] [sidecar-url] [vobsub-idx-url]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time "$(( ${4:-31} + 60 ))" -G "$BASE/subtest" --data-urlencode "url=$2" \
      --data-urlencode "route=${3:-native}" --data-urlencode "seconds=${4:-31}" \
      ${5:+--data-urlencode "sidecar=$5"} ${6:+--data-urlencode "index=$6"} \
      ${BALE_SUBTEST_SHOW:+--data-urlencode "show=$BALE_SUBTEST_SHOW"}
    ;;
  suboverlay)
    case "${2:-stats}" in
      stats)
        if [[ "$#" -gt 2 ]]; then
          echo 'usage: scripts/bale-debug.sh suboverlay [stats|events [N]|load <http(s)-url> [font-url...]|clear]' >&2
          exit 2
        fi
        curl --fail-with-body -sS --max-time 5 "$BASE/suboverlay"
        ;;
      events)
        if [[ "$#" -gt 3 || ! "${3-50}" =~ ^[0-9]{1,3}$ ]] || (( 10#${3-50} < 1 || 10#${3-50} > 500 )); then
          echo 'usage: scripts/bale-debug.sh suboverlay events [N] (1–500, default 50)' >&2
          exit 2
        fi
        curl --fail-with-body -sS --max-time 5 -G "$BASE/suboverlay" --data-urlencode "events=$((10#${3-50}))"
        ;;
      load)
        if [[ "$#" -lt 3 || "$#" -gt 19 ]]; then
          echo 'usage: scripts/bale-debug.sh suboverlay load <http(s)-url> [font-url, up to 16...]' >&2
          exit 2
        fi
        suboverlay_args=(--data-urlencode "action=load" --data-urlencode "url=$3")
        for suboverlay_font in "${@:4}"; do
          suboverlay_args+=(--data-urlencode "font=$suboverlay_font")
        done
        # The app allows 15 s for the headers and 15 s for the body of each download.
        curl --fail-with-body -sS --max-time "$(( 40 + 30 * ($# - 3) ))" -X POST -G "$BASE/suboverlay" "${suboverlay_args[@]}"
        ;;
      clear)
        if [[ "$#" -ne 2 ]]; then
          echo 'usage: scripts/bale-debug.sh suboverlay clear' >&2
          exit 2
        fi
        curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/suboverlay" --data-urlencode "action=clear"
        ;;
      *)
        echo 'usage: scripts/bale-debug.sh suboverlay [stats|events [N]|load <http(s)-url> [font-url...]|clear]' >&2
        exit 2
        ;;
    esac
    ;;
  captions)
    if [[ "$#" -gt 2 || ( "$#" == 2 && ! "$2" =~ ^(cc[1-4]?|off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh captions [cc|cc1|cc2|cc3|cc4|off]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/captions"
    else
      # A pick may wait for the Off replan a server subtitle needs first (15 s) and the remount it brings.
      curl --fail-with-body -sS --max-time 45 -X POST -G "$BASE/captions" --data-urlencode "action=$2"
    fi
    ;;
  audio-track)
    if [[ "$#" -gt 2 || ( "$#" == 2 && ! "$2" =~ ^[0-9]+$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh audio-track [<ordinal>]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/audio-track"
    else
      # A pick may replan (15 s) and remount.
      curl --fail-with-body -sS --max-time 45 -G "$BASE/audio-track" --data-urlencode "ordinal=$2"
    fi
    ;;
  engine-events)
    if [[ "$#" -gt 2 || ( "$#" == 2 && ! "$2" =~ ^(on|off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh engine-events [on|off]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/engine-events"
    else
      curl --fail-with-body -sS --max-time 5 -G "$BASE/engine-events" --data-urlencode "on=$([[ "$2" == on ]] && echo 1 || echo 0)"
    fi
    ;;
  playtest-present)
    present_usage='usage: scripts/bale-debug.sh playtest-present <http(s)-url|@file> [seconds] [target=bgra|fp16|rgb10] [hdr=on|off] (1–60 s, default 10)'
    present_seconds="${3:-10}"
    if [[ "$#" -lt 2 || "$#" -gt 5 || ! "$present_seconds" =~ ^([1-9]|[1-5][0-9]|60)$ ]]; then
      echo "$present_usage" >&2
      exit 2
    fi
    present_args=()
    declare -A present_seen=()
    for option in "${@:4}"; do
      name="${option%%=*}"
      if [[ ! "$option" =~ ^(target=(bgra|fp16|rgb10)|hdr=(on|off))$ || -n "${present_seen[$name]:-}" ]]; then
        echo "$present_usage" >&2
        exit 2
      fi
      present_seen[$name]=true
      present_args+=(--data-urlencode "$option")
    done
    present_data="url=$2"
    if [[ "$2" == @* ]]; then
      if [[ ! -r "${2#@}" ]]; then
        echo 'URL file is not readable' >&2
        exit 2
      fi
      # curl reads the file directly: the URL never reaches output or curl's argument list.
      present_data="url@${2#@}"
    fi
    # 20 s engine open, 3 s handle wait, HDMI switch and restore.
    curl --fail-with-body -sS --max-time "$((present_seconds + 45))" -G "$BASE/playtest-present" \
      --data-urlencode "$present_data" --data-urlencode "seconds=$present_seconds" "${present_args[@]}"
    ;;
  playtest|playtest-ffmpeg|playtest-engine)
    playtest_route="$1"
    playtest_seconds="${3:-3}"
    playtest_max_seconds=10
    playtest_max_args=3
    playtest_open_margin=9
    playtest_mode_args=()
    if [[ "$playtest_route" == playtest-engine ]]; then
      playtest_max_seconds=60
      playtest_max_args=5
      # 20 s engine open budget plus teardown (rust-ffmpeg adds up to 30 s FFmpeg create).
      playtest_open_margin=30
      [[ "${4:-cs}" == rust-ffmpeg ]] && playtest_open_margin=60
      playtest_mode_args=(--data-urlencode "mode=${4:-cs}")
      # Output format of the Rust probe only; the other modes have no such option.
      [[ "$#" -ge 5 ]] && playtest_mode_args+=(--data-urlencode "$5")
    fi
    if [[ "$playtest_route" == playtest-ffmpeg ]]; then
      playtest_max_seconds=60
      playtest_max_args=14
      # 30 s native create + 15 s MediaOpened + 5 s response/cleanup margin.
      playtest_open_margin=50
      playtest_mode_args=(--data-urlencode "mode=${4:-auto}")
    fi
    if [[ "$#" -lt 2 || "$#" -gt "$playtest_max_args" || ! "$playtest_seconds" =~ ^([1-9]|[1-5][0-9]|60)$ ]] \
      || (( playtest_seconds > playtest_max_seconds )) \
      || [[ "$playtest_route" == playtest-ffmpeg && ! "${4:-auto}" =~ ^(auto|software|system)$ ]] \
      || [[ "$playtest_route" == playtest-engine && ! "${4:-cs}" =~ ^(cs|rust|rust-ffmpeg)$ ]] \
      || [[ "$playtest_route" == playtest-engine && "$#" -ge 5 && ( "$4" != rust || ! "$5" =~ ^target=(bgra|fp16|rgb10)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh playtest <http(s)-url|suite> [seconds] (1–10, default 3; suite needs timeout 300)' >&2
      echo '       scripts/bale-debug.sh playtest-engine <http(s)-url|@file|suite> [seconds] [cs|rust|rust-ffmpeg] [target=bgra|fp16|rgb10] (1–60 s, default 3; default cs; target needs seconds and rust, default bgra)' >&2
      echo '       scripts/bale-debug.sh playtest-ffmpeg <http(s)-url|@file|suite> [seconds] [auto|software|system] [threads=N] [10bit=on|off] [rate=R] [ahead=N] [delay=N] [prio=N] [maxres=0|1|default] [dpb=N|default] [hdr=on|off|default] [grain=dav1d|d3d11|off|on|default] (1–60 s, default 3; tuning requires seconds/mode)' >&2
      exit 2
    fi
    if [[ "$playtest_route" == playtest-ffmpeg ]]; then
      declare -A playtest_tuning_seen=()
      for option in "${@:5}"; do
        name="${option%%=*}"
        value="${option#*=}"
        valid_tuning=false
        case "$option" in
          ahead=*|delay=*) [[ "$value" =~ ^0*([0-9]|[1-5][0-9]|6[0-4])$ ]] && valid_tuning=true ;;
          prio=*) [[ "$value" =~ ^0*[0-2]$ ]] && valid_tuning=true ;;
          maxres=*) [[ "$value" == default || "$value" =~ ^0*[01]$ ]] && valid_tuning=true ;;
          dpb=*) [[ "$value" == default || "$value" =~ ^0*([0-9]|1[0-6])$ ]] && valid_tuning=true ;;
          hdr=*) [[ "$value" =~ ^(on|off|default)$ ]] && valid_tuning=true ;;
          grain=*) [[ "$value" =~ ^(dav1d|d3d11|off|on|default)$ ]] && valid_tuning=true ;;
          threads=*) [[ "$value" =~ ^0*([0-9]|1[0-6])$ ]] && valid_tuning=true ;;
          10bit=*) [[ "$value" =~ ^(on|off)$ ]] && valid_tuning=true ;;
          rate=*) [[ "$value" =~ ^(0*[.][5-9][0-9]*|0*1([.][0-9]*)?|0*2([.]0*)?)$ ]] && valid_tuning=true ;;
        esac
        if [[ "$valid_tuning" != true || -n "${playtest_tuning_seen[$name]:-}" ]]; then
          echo 'tuning after seconds/mode: [threads=N] [10bit=on|off] [rate=R] [ahead=N] [delay=N] [prio=N] [maxres=0|1|default] [dpb=N|default] [hdr=on|off|default] [grain=dav1d|d3d11|off|on|default], any order, no duplicates; N=0–16 (0=CPU count), R=0.5–2.0, ahead/delay=0–64, prio=0–2 (0=off, 1=above normal, 2=highest); system video only: maxres=0–1, dpb=0–16 (0=unset), default = omitted; hdr=on|off forces wrapper HdrSupport Enabled/Disabled (default Automatic); software mode uses CPU buffers and GPU grain on D3D11; grain=on/dav1d keeps dav1d, d3d11=GPU on D3D11 (bale.60), off=export-only (wrapper 2.1.0-bale.10+)' >&2
          exit 2
        fi
        playtest_tuning_seen[$name]=true
        playtest_mode_args+=(--data-urlencode "$option")
      done
    fi
    playtest_url() {
      local url_data="url=$1"
      if [[ "$1" == @* ]]; then
        if [[ ! -r "${1#@}" ]]; then
          echo 'URL file is not readable' >&2
          return 2
        fi
        # curl reads the file directly: the URL never reaches output or curl's argument list.
        url_data="url@${1#@}"
      fi
      curl --fail-with-body -sS --max-time "$((playtest_seconds + playtest_open_margin))" -G "$BASE/$playtest_route" \
        --data-urlencode "$url_data" --data-urlencode "seconds=$playtest_seconds" "${playtest_mode_args[@]}"
    }
    if [[ "$2" == suite ]]; then
      suite_base='https://raw.githubusercontent.com/chromium/chromium/main/media/test/data'
      suite_status=0
      for sample in \
        bear-1280x720.mp4 \
        bear-hevc-frag.mp4 \
        bear-320x240-v_frag-hevc.mp4 \
        bear-vp9.webm \
        bear-av1.mp4 \
        bear-av1.webm \
        bear-av1-320x180-10bit.mp4 \
        bear-ac3-only-frag.mp4 \
        bear-eac3-only-frag.mp4 \
        bear-flac.mp4 \
        bear-opus.mp4; do
        printf '\n=== %s ===\n' "$sample"
        playtest_url "$suite_base/$sample" || suite_status=$?
      done
      exit "$suite_status"
    fi
    playtest_url "$2"
    ;;
  wait)
    shift
    wait_timeout=8000
    wait_args=()
    wait_usage='usage: scripts/bale-debug.sh wait [--timeout MS] {page <substring>|loaded|text <substring>|focus <substring>} (0–15000 ms)'
    while (( $# > 0 )); do
      if [[ "$1" == --timeout ]]; then
        if [[ "$#" -lt 2 || ! "$2" =~ ^[0-9]{1,5}$ ]]; then
          echo "$wait_usage" >&2
          exit 2
        fi
        wait_timeout=$((10#$2))
        shift 2
      else
        wait_args+=("$1")
        shift
      fi
    done
    if (( wait_timeout > 15000 )); then
      echo "$wait_usage" >&2
      exit 2
    fi
    case "${wait_args[0]:-}" in
      loaded) valid_wait=$(( ${#wait_args[@]} == 1 )) ;;
      page|text|focus)
        if [[ "${wait_args[*]:1}" == *[![:space:]]* ]]; then valid_wait=1; else valid_wait=0; fi
        ;;
      *) valid_wait=0 ;;
    esac
    if (( ! valid_wait )); then
      echo "$wait_usage" >&2
      exit 2
    fi
    # Leave room for dispatch and the summary response, still below the usual outer timeout 20.
    curl --fail-with-body -sS --max-time "$(( (wait_timeout + 999) / 1000 + 2 ))" -G "$BASE/wait" \
      --data-urlencode "for=${wait_args[*]}" --data-urlencode "timeout=$wait_timeout"
    ;;
  goto)
    shift
    curl --fail-with-body -sS -X POST -G "$BASE/goto" --data-urlencode "target=$*"
    ;;
  targets) curl -fsS "$BASE/targets" ;;
  tree) curl -fsS "$BASE/tree" ;;
  gpu-timing)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh gpu-timing [on|off]' >&2
      exit 2
    fi
    if [[ "$#" -eq 1 ]]; then curl --fail-with-body -sS "$BASE/gpu-timing"
    else curl --fail-with-body -sS -X POST "$BASE/gpu-timing?mode=$2"; fi
    ;;
  tonemap-debug)
    words='noselftest|nostate|nostaged|gammachroma|fixedpeak|bilinearchroma|bayerdither'
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^($words)(,($words)){0,6}$ ) ]]; then
      echo "usage: scripts/bale-debug.sh tonemap-debug [comma-separated ${words//|/,}]" >&2
      exit 2
    fi
    curl --fail-with-body -sS -X POST "$BASE/tonemap-debug?flags=${2-}"
    ;;
  tonemap-size)
    if [[ "$#" -ne 1 && "$#" -ne 3 ]] || [[ "$#" -eq 3 && ( ! "$2" =~ ^[0-9]+$ || ! "$3" =~ ^[0-9]+$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh tonemap-size [W H]' >&2
      exit 2
    fi
    curl --fail-with-body -sS -X POST "$BASE/tonemap-size?width=${2:-0}&height=${3:-0}"
    ;;
  memprobe)
    memprobe_usage() {
      echo 'usage: scripts/bale-debug.sh memprobe cpu|d3d11|d3d12|mixed [step=100] [max=3400] [cpu=1000] (MiB; step/max 1-4096, step<=max; GPU max>=128; cpu 0-4096, mixed only)' >&2
      exit 2
    }
    (( $# >= 2 )) || memprobe_usage
    mode="$2"
    [[ "$mode" =~ ^(cpu|d3d11|d3d12|mixed)$ ]] || memprobe_usage
    shift 2
    step=100 max=3400 cpu=1000
    seen=' '
    args=(--data-urlencode "mode=$mode")
    for arg in "$@"; do
      [[ "$arg" =~ ^(step|max|cpu)=([0-9]{1,4})$ ]] || memprobe_usage
      key="${BASH_REMATCH[1]}" value="${BASH_REMATCH[2]}"
      [[ "$seen" != *" $key "* ]] || memprobe_usage
      seen+="$key "
      value=$((10#$value))
      if [[ "$key" == cpu ]]; then
        [[ "$mode" == mixed ]] && (( value <= 4096 )) || memprobe_usage
      else
        (( value >= 1 && value <= 4096 )) || memprobe_usage
      fi
      printf -v "$key" '%s' "$value"
      args+=(--data-urlencode "$key=$value")
    done
    (( step <= max )) || memprobe_usage
    [[ "$mode" == cpu ]] || (( max >= 128 )) || memprobe_usage
    curl --fail-with-body -sS --max-time 300 -G "$BASE/memprobe" "${args[@]}"
    ;;
  tonemap-bench)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^[0-9]{1,3}$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh tonemap-bench [N]   (N timed applies per arm, 1-240, default 60)' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 600 -X POST "$BASE/tonemap-bench?frames=${2:-60}"
    ;;
  tonemap-churn)
    if [[ "$#" -gt 3 || ( "$#" -ge 2 && ! "$2" =~ ^[0-9]+$ ) || ( "$#" -eq 3 && "$3" != control ) ]]; then
      echo 'usage: scripts/bale-debug.sh tonemap-churn [N] [control]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 900 -X POST "$BASE/tonemap-churn?n=${2:-40}${3:+&control=1}"
    ;;
  toast)
    if [[ "$#" != 2 || ! "${2:-}" =~ ^(requests|exit|version|buffering|card|card-status|sample)$ ]]; then
      echo 'usage: scripts/bale-debug.sh toast {requests|exit|version|buffering|card|card-status|sample}' >&2
      exit 2
    fi
    curl -fsS -X POST "$BASE/toast?kind=$2"
    ;;
  fault)
    if [[ "$#" != 2 || ( "${2:-}" != profiles && "${2:-}" != search && "${2:-}" != catalog && "${2:-}" != home && "${2:-}" != home-empty && "${2:-}" != requests && "${2:-}" != requests-empty && "${2:-}" != request-detail && "${2:-}" != change-account && "${2:-}" != playback ) ]]; then
      echo "usage: scripts/bale-debug.sh fault {profiles|search|catalog|home|home-empty|requests|requests-empty|request-detail|change-account|playback}" >&2
      exit 2
    fi
    curl -fsS -X POST "$BASE/fault/$2"
    ;;
  show)
    case "${*:2}" in
      login) route=login ;;
      "login expired") route=login/expired ;;
      "login password") route=login/password ;;
      servers) route=servers ;;
      accounts) route=accounts ;;
      server) route=server ;;
      "server http-warning") route=server/http-warning ;;
      "server discovery") route=server/discovery ;;
      "profiles manage") route=profiles/manage ;;
      "profile create") route=profile/create ;;
      "profile edit") route=profile/edit ;;
      "profile picture") route=profile/picture ;;
      "profile pin") route=profile/pin ;;
      home) route=home ;;
      "requests sample") route=requests-sample ;;
      *)
        echo "usage: scripts/bale-debug.sh show {login|login expired|login password|servers|accounts|server|server http-warning|server discovery|profiles manage|profile create|profile edit|profile picture|profile pin|home|requests sample}" >&2
        exit 2
        ;;
    esac
    curl --fail-with-body -sS -X POST "$BASE/show/$route"
    ;;
  *)
    sed -n '/^#/{s/^# \{0,1\}//;p;};/^set /q' "$0"
    exit 2
    ;;
esac
