#!/usr/bin/env bash
# Drives and inspects Bale on the console through its development debug server (native/bale-app/src/debug_server).
# Requires XBOX_HOST to be set to the console host.
#
#   scripts/bale-debug.sh log                   follow the live log (Ctrl+C to stop)
#   scripts/bale-debug.sh press down a          press buttons in order: up down left right a b menu view lb rb lt rt
#   scripts/bale-debug.sh key enter             keystrokes by name: enter escape tab down back f5...
#   scripts/bale-debug.sh type dune             type text as real keystrokes
#   scripts/bale-debug.sh focus                 focused element, text, and v2 landing card geometry and caption state
#   scripts/bale-debug.sh where                 page, server version, player, overlays and focus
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
#   scripts/bale-debug.sh packet-source [on|files|off]   from the next attempt: on (default) = HuitzilAV reads MKV, MP4, the server's remuxes in one stream (H.264, HEVC, AV1) and its
#                                               playlists (HLS); files = all but the playlists; off = FFmpeg's demuxers read everything
#   scripts/bale-debug.sh frame-trace [reset]   last 300 software-video late deliveries: stream waits, delivery gaps or other; reset clears trace/totals
#   scripts/bale-debug.sh threads [seconds]     per-thread CPU over 1–30 s (default 10), in cores, grouped by thread name or start module; plus whole process
#   scripts/bale-debug.sh ui-delay [seconds]    how long the UI thread keeps a call waiting over 1–30 s (default 10), one call every 10 ms: what a page's response loses to work beside it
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
#   scripts/bale-debug.sh delivery [hls|hls-h264|progressive|auto]   next playback attempts: force HLS (hls-h264: without the HEVC claims, so transcodes come as H.264 TS) or the progressive remux, or restore auto (default); memory only until reset/restart; no args = status
#   scripts/bale-debug.sh ffmpeg-tune [decoder=auto|system|software|default] [tonemap=off|bt2390|hable|default] [colorinfo=on|off|default] [readahead=on|off|default] [readsize=N|default] [prefetch=N|default] [buffer=ms|default] [ahead=N|default] [delay=N|default] [prio=N|default] [maxres=0|1|default] [dpb=N|default] [hdr=on|off|default] [fastseek=on|off|default] [openat=window|exact|seek|off|default] [pool=stream|ffmpeg|default] [white=nits|default] [grain=dav1d|d3d11|off|on|default] [threads=N|default] [swfallback=on|off|default] [d3d12probe=on|off|default] [switchinplace=on|off|default] [pcmtype=on|off|default] [dolbytype=1|2|3|off|default] [truehd=on|off|default] [flac=on|off|default] [swr=on|off|default] [opus=on|off|default] [vorbis=on|off|default] [subpackets=on|off|default] [codecpar=on|off|default] [dolbysys=on|off|auto|default] [dolbylevel=off|on|default] [demux=play|shadow|packets|off|default] [dolbyreopen=on|off|default] [startstack=0..64|default] [alac=on|off|default] [mp2=on|off|default] [pcm=on|off|default]
#                                               openat=: where a direct play opens (wrapper bale.146): window = a keyframe 5 s before to 3 s after its start, exact = the start itself, seek = only once the engine seeks there, off = at 0 and an exact seek; default = release (window for a resume, exact otherwise)
#                                               switchinplace=off: skip the release in-place audio switch (bale_audio_switch_in_place unset, no feed); on/default = release
#                                               opus=on: wrapper bale.112 bale_opus_decoder=1 (Opus decoded by bale_gpu instead of FFmpeg); off/default = release (unset)
#                                               vorbis=on: wrapper bale.113 bale_vorbis_decoder=1 (Vorbis decoded by bale_gpu instead of FFmpeg); off/default = release (unset)
#                                               swr=off: leave wrapper bale.111 bale_swr unset (FFmpeg's swresample converts decoded audio); on/default = release (bale_gpu converts)
#                                               subpackets=off: leave wrapper bale.154 bale_sub_packets unset (FFmpeg decodes the film's own PGS, DVD and DVB subtitles); on/default = release (HuitzilAV in bale_gpu reads and draws them)
#                                               flac=off: leave wrapper bale.110 bale_flac_decoder unset (FFmpeg's FLAC decoder); on/default = release (bale_gpu decoder)
#                                               truehd=off: leave wrapper bale.108 bale_truehd_decoder unset (FFmpeg's TrueHD decoder); on/default = release (bale_gpu decoder)
#                                               pcmtype=off: leave wrapper bale.104 bale_pcm_uniform_type unset; on/default = release (=1 on direct plays: decoded audio as float 48 kHz 7.1)
#                                               dolbytype=1|2|3|off: wrapper bale.103 bale_dolby_uniform_type (1 = AC-3 as E-AC-3, 2 = also max Dolby channels, 3 = as 2 but AC-3 without an E-AC-3 track; off = unset) on direct plays; default = release (3)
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
#                                               next FFmpeg player attempt only; on = 64 MiB / 30 s, readsize 16384–1048576 bytes, prefetch 2–16 = Bale's older film reader that many MiB ahead (default = the engine's reader), buffer = MediaStreamSource.BufferTime 0–5000 ms (FFmpegInteropX sets 0)
#                                               software video only: ahead 0–64 decoded frames (0=off), delay 0–64 dav1d frames (0=dav1d default)
#                                               prio 0–2 (0=off, 1=THREAD_PRIORITY_ABOVE_NORMAL, 2=THREAD_PRIORITY_HIGHEST); software video only, release default unset
#                                               grain=default: GPU (d3d11 default); on/dav1d: dav1d; off: export-only (software video; wrapper 2.1.0-bale.10+)
#                                               software AV1 uses D3D11 CPU output and GPU grain
#                                               system/passthrough video only: maxres 0–1, dpb 0–16 (0=unset); both default unset, opt-in pending wrapper release/repin
#                                               software-video release defaults: ahead=16, buffer=1000 ms, delay unset; above 1080p (width >1920 or height >1080) ahead=8, buffer=500 ms, delay=6
#                                               key i / where show applied settings and demand block waits (count/max/total ms)
#   scripts/bale-debug.sh mem [peaks-reset]   the app's memory (App memory level, held pressure, memory events) + GPU ledger; peaks-reset resets ledger peaks
#     Memory split: app total = counted video + live Rust heaps (core/gpu; rav1g n/a) + approximate decoded artwork + other; missing counters stay in other.
#   scripts/bale-debug.sh mem pressure [<MiB>|gpu <MiB>|release]   hold more memory until released (MiB 1-4096, adds up): native 64 MiB blocks,
#                                               committed and touched, or gpu = D3D11 textures on a Bale-owned device (the first gpu request is >= 128 MiB:
#                                               its two timing textures); refused past AppMemoryUsageLimit - 200 MiB; release frees it all; no args = what is
#                                               held; memory only (docs/ui-memory.md, "Memory pressure")
#   scripts/bale-debug.sh speed [check|test]     connection speed test state; check = read + due quick test; test = Test speed (accurate, manual)
#   scripts/bale-debug.sh buffering [stall [ms]]   buffering-quality state; stall = inject a network stall (default 8000 ms; >= 6000 lowers on Auto)
#   scripts/bale-debug.sh rust-landing [stats]        Home, a library's Recommended and For You (drawn by native/bale-ui): the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-detail [stats]  every title's Detail is a page of native/bale-app, drawn by native/bale-ui (the only Detail page): the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-search [stats]  the top bar's Search (a page of native/bale-app; no switch): the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-calendar [stats]  the Calendar drawn by native/bale-ui (no switch; month picker drawn over the shell, filter menu is the shared menu): the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-pages [stats|fail-on|fail-off]  fail-on: every Search, person, grid, landing, Who's watching, Choose a picture, New/Edit profile, sign-in, Settings, Accounts, Change account, Customize Home, Requests, Request detail, Calendar and Detail open fails, so the page shows "This page couldn't open" with Retry (ST-6) until fail-off
#   scripts/bale-debug.sh rust-shell [stats|fail-on|fail-off|offline-on|offline-off]  the shell's top bar and its menus drawn by native/bale-ui (the only bar): the bar's size, tabs, menus, keys and drawing; fail-on/off force the bar-down path; offline-on/off show the offline pill
#   scripts/bale-debug.sh rust-dialogs [stats|fail-on|fail-off]  every dialog (confirmations, Leave Bale?, readers, link dialog, PIN pad) is the layer's over every page (native/bale-app/src/overlays); stats (default): forced failure, last open failure and the open dialog's JSON; fail-on: every dialog open fails and takes its safe answer with the "This couldn't open" toast (ST-6a) until fail-off
#   scripts/bale-debug.sh rust-home-sections [stats]  Customize Home drawn by native/bale-ui (no switch; panels and the reset prompt over it): the open page's JSON, app memory, handles
#   scripts/bale-debug.sh toast {requests|exit|version|buffering|card|card-status|sample}  show a toast as its caller does (requests on Requests, version/buffering in the player, the rest anywhere; sample: two lines; card-status: the card menu's failed-action line, not a toast); rust-ui stats prints its state
#   scripts/bale-debug.sh rust-requests [stats]  Requests (the shared Rust landing) and Request detail (the Rust Detail page) drawn by native/bale-ui (no switch; the layer over the pages shows their toasts and questions): the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-player [fail-on|fail-off|stats]  force player layer opens to fail or report status
#   scripts/bale-debug.sh rust-profile-editor [stats]  New/Edit profile and Choose a picture, pages of native/bale-app; stats: as rust-search
#   scripts/bale-debug.sh rust-signin [stats]  the sign-in pages are always drawn by native/bale-ui; stats: as rust-search
#   scripts/bale-debug.sh rust-profiles [stats]  Who's watching, a page of native/bale-app (no switch): the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-settings [stats]  Settings, Accounts and Change account drawn by native/bale-ui (no switch): the open page's JSON, app memory, handles
#   scripts/bale-debug.sh rust-ui trueline [out.json]  the open Rust landing, grid or Detail page at rest as Trueline screen JSON
#                                                   (epx; stdout, or saved to out.json). For Trueline's "picture", take
#                                                   scripts/xbox-screenshot.sh at the same moment; its "scale" is the
#                                                   screenshot's pixels per epx (screenshot width / screen.width: 4 for
#                                                   4K output, 2 for 1080p): read it from the picture, don't assume it
#   scripts/bale-debug.sh rust-grid [stats] History, Watchlist, Favorites, Explore all, Collections, Library Browse drawn by native/bale-ui (no switch): the open page's JSON, app memory, handles
#   scripts/bale-debug.sh frame-log [on|off]    next playback attempt: one bale.log line per video sample record (frame: t= pts= dur= pos= lead= kind= flags=) and per engine
#                                               playback event (frame-event: t= kind= pos=); t = QueryPerformanceCounter ms, pts/dur/pos = 100 ns ticks, lead = ms; join with the
#                                               fork's 'Bale rav1g stage' lines on pts; default off, memory only; no args = status (docs/player-plan.md)
#   scripts/bale-debug.sh start-budget [seconds=1..120|default] [hang=none|open|ready]  start budget per mount (45 s default) for new mounts; hang applies to the next mount only: open = its open never finishes, ready = MediaOpened never seen; memory only; no args = status + the current mount's budget
#   scripts/bale-debug.sh seek-watchdog [seconds=1..120|default] [hang=none|once]  seek watchdog per local seek (15 s default) for new seeks; hang=once: the next local seek is watched but never reaches the source (first time: same-plan remount at the target; armed again after it: failure replan); memory only; no args = status + the watched seek
#   scripts/bale-debug.sh media-fault [server=0..600] [outage=0..600] [hang=0..600] [empty-tail=0..20]  server: no request of the app gets a connection for that many seconds, films included (0 brings it back); outage: every Rust media request (range opens and blocks, HLS playlists and segments, progressive open) and open body read fails as a network error for that many seconds (0 ends it); hang: they get no answer instead for that many seconds, each failing after 30 s; empty-tail: the next HLS mount answers that many of a complete playlist's last segments itself with no media, as Silo does past a transcode's real end (0 disarms); memory only; no args = status + the Rust streams' recovery counters
#   scripts/bale-debug.sh storage   what is stored on this device: each setting's name (or its pattern) with type and length, known or unknown to the app; vault entries per resource; files. Never a value
#   scripts/bale-debug.sh engine-target [auto|bgra|rgb10|fp16]   next engine attempt's swap-chain format (MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT): auto (default, follows output-depth policy) | force bgra | rgb10 | fp16; wins over output-depth; memory only; no args = status
#   scripts/bale-debug.sh overlays             card overlays as Silo's settings say: source (profile|server-default|built-in), preset,
#                                               the document, computed badge sizes for poster and wide cards, the focused card's badges per position
#   scripts/bale-debug.sh artwork-loads [clear]       native picture-cache measurements for recent page loads
#   scripts/bale-debug.sh output-depth [display|source]   next engine mount's output: display (default, as in release) caps SDR P010 at HDMI depth (AV1 too since 11-26), keeps HDR passthrough at rgb10; source always gives P010 rgb10; NV12/unknown stay bgra; memory only; no args = status
#   scripts/bale-debug.sh av1-decoder [dav1d|rav1g]   next playback attempt's software AV1 decoder: rav1g (default, as in release since 11-26) = GPU decode on the fork's provider (bale_av1_decoder=1, 250 ms BufferTime, dav1d remount once at <=1080p on failure), only with a usable rav1g.dll | dav1d = CPU buffers/grain on D3D11, capped at 1080p; memory only; no args = status (+ whether rav1g.dll is packaged and usable)
#   scripts/bale-debug.sh rav1g-tune [inflight=1-8|default] [perf=on|frames|off|default] [parse=1|2|default] [outtex=0-64|default] [images=0-16|default] [display=on|off|default] [flush=on|off|default]   rav1g provider knobs (fork bale.87: flush=off drains only after a seek; fork bale.52: feeder units in flight, rav1g CPU/GPU ms in the delivery line, frames in parse; bale.56: player-side texture cap, 0 = none); rav1g route only; memory only; no args = status
#   scripts/bale-debug.sh av1-claim [1080|2160|2160-dav1d]   next playback attempt's AV1 software-decode claim: 2160 (default, as in release since 11-26) adds rav1g's 2160p60 40 Mbps entry only with rav1g and a usable rav1g.dll; dav1d claims 1080p60 | 2160-dav1d = that entry with dav1d too (memory/stress tests only) | 1080 = 1080p60 only; memory only (restart resets); no args = status
#   scripts/bale-debug.sh network-limits [on|off|default|status]  whether the server's speed limits apply to the next playback; off
#                                               from the first play command until restart, so the server forces no transcode; no args = status
#   scripts/bale-debug.sh display-match [on|off|status]  match content HDMI resolution/refresh on the next playback; default off, memory only (restart resets); no args = status
#   scripts/bale-debug.sh hdr pretend|off|status  next attempt: pretend HDR10, skip HDMI switching for console SDR tone mapping; default off, memory only
#   scripts/bale-debug.sh seek <seconds> [pause]  shared absolute-source seek (native/FFmpeg/HLS, reanchors outside the mounted window); optional pause
#   scripts/bale-debug.sh play                  resume the active native/FFmpeg/HLS player, including after seek <seconds> pause
#   scripts/bale-debug.sh pause                 pause the active player; play/pause/toggle print source/player positions and resulting state
#   scripts/bale-debug.sh toggle                toggle play/pause; fails if no player is mounted or it is still opening
#   scripts/bale-debug.sh key j                 player: skip back 10s (same as press lt); one skip per press, ignores repeats
#   scripts/bale-debug.sh key l                 player: skip forward 30s (same as press rt); passive bar/chip hides after 1200ms
#   scripts/bale-debug.sh key i                 player: toggle stats (same as press view); where includes counters even when hidden
#   scripts/bale-debug.sh caps [section]        the display and its modes, the console's model, system version and memory, the sound output and its mix
#                                               (section: display, platform, device or graph; what it decodes is in docs/player-plan.md)
#   scripts/bale-debug.sh audio-probe           audio passthrough probe: exclusive-mode IsFormatSupported for each IEC 61937 bitstream
#                                               (AC-3, E-AC-3, DTS, DTS-HD, TrueHD/MAT) and PCM format, the shared mix format and spatial audio;
#                                               never initializes the endpoint, so it is safe during playback (docs/audio-passthrough.md)
#   scripts/bale-debug.sh audio-tap {pre|post} <seconds> <out-prefix>  debug audio tap: arms the point for 1-30 s, waits until the
#                                               capture ends (full) or seconds + 5 s pass, then saves <out-prefix>.wav (float32
#                                               WAVE_FORMAT_EXTENSIBLE, the stream's channel mask) and <out-prefix>.json (event log:
#                                               blocks, gaps, discontinuities, switches, errors) and disarms. pre = the PCM the FFmpeg
#                                               wrapper hands to Media Foundation; post = after Media Foundation's decoders, before
#                                               the audio renderer (needs audio-tap effect on before the playback starts)
#   scripts/bale-debug.sh audio-tap [status]    both points' state and the POST effect
#   scripts/bale-debug.sh audio-tap effect {on|off}  insert the POST effect in every following engine open (memory only)
#   scripts/bale-debug.sh audio-out-test [seconds] [freq] [channels=2|6|8]  bale_gpu's exclusive-mode output (offload
#                                               fallbacks): a tone (default 440 Hz, 20-20000) on front L/R in PCM 24-in-32 at 48 kHz, 8 channels
#                                               by default (the console's 7.1), for 1-30 s (default 5), synced to a wall-clock video position;
#                                               reports create/Initialize HRESULTs and the path, period/buffer, clock drift, underruns, sync
#                                               corrections and the final status. Takes the endpoint: refused (409) during playback
#   scripts/bale-debug.sh audio-out-test variants  Initialize variants: offload first (exclusive within GetBufferSizeLimits,
#                                               shared), then flags/timing, properties, formats, AC-3/E-AC-3; a fresh client per row, released
#                                               without Start (nothing plays), 150 ms between rows; 409 during playback
#   scripts/bale-debug.sh suboverlay [stats|events [N]|load <url> [font-url...]|clear|renderer libass|ass-rs]  Bale's own subtitle renderer over the open player:
#                                               load a subtitle file (.srt = SubRip, .vtt = WebVTT, else ASS/SSA; fonts are added first),
#                                               clear it, or print its counters (default); events: the last N (1-500, default 50)
#                                               image subtitle events the bitmap sink received since the last bind, oldest first, and totals
#                                               renderer: what draws every script loaded from then on, the player's own too (libass until told);
#                                               stats then also says which one draws, ass-rs's fallbacks to libass and why, fonts, times and
#                                               whether it has AVX2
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
#   scripts/bale-debug.sh targets               what a screen reader finds on screen, a line each: what has the focus is marked with *
#   scripts/bale-debug.sh fault profiles        fail the next picker profile-list load once
#   scripts/bale-debug.sh fault search          fail the next title-search request once
#   scripts/bale-debug.sh fault catalog         fail the next page a grid reads once (History, Watchlist, a library's Browse, ...); Retry then uses the server
#   scripts/bale-debug.sh fault home            fail the next Home load once (quiet refresh keeps existing rows)
#   scripts/bale-debug.sh fault home-empty      return no rows on the next Home load once
#   scripts/bale-debug.sh fault requests        fail the next Requests hub load once
#   scripts/bale-debug.sh fault requests-empty  return no Requests rows on the next hub load once
#   scripts/bale-debug.sh fault request-detail  fail the next request-detail load once
#   scripts/bale-debug.sh fault playback        inject a decoder failure now: the first call replans; a second call after the replan shows the error screen with Retry
#   scripts/bale-debug.sh gpu-timing [on|off]   stage GPU time (event queries, total upper bound) for next playback; no args = status
#   scripts/bale-debug.sh memprobe cpu|d3d11|d3d12|mixed [step=100] [max=3400] [cpu=1000]
#                                               idle-only memory limit probe; MiB, step/max 1-4096, step<=max; GPU max>=128 (includes timing pair); cpu 0-4096, mixed only
#   scripts/bale-debug.sh tonemap-bench [N]   bale_gpu stage GPU time per apply (GPU timestamps, private device): the two pixel passes vs the compute pass, to NV12 and P010, at the sizes films play in; N timed applies per arm (1-240, default 60); not in the player, gpu-timing off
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
#   scripts/bale-debug.sh show search-request some|none|people|filter  Search with made-up titles to request: under results, without any, under people, and as the filter "Request" (no search; nothing opens)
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
    # TERM can arrive before the first sleep starts (a loaded machine): nap must be set before the trap can run,
    # or set -u aborts the trap with an "unbound variable" line on stderr.
    nap=''
    trap '[[ -n "$nap" ]] && kill "$nap" 2>/dev/null; exit 0' TERM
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
  ui-delay)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^([1-9]|[12][0-9]|30)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh ui-delay [1-30 seconds, default 10]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 45 -G "$BASE/ui-delay" ${2:+--data-urlencode "seconds=$2"}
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
  caps)
    case "$#:${2:-}" in
      1: | 2:display | 2:platform | 2:device | 2:graph) ;;
      *) echo 'usage: scripts/bale-debug.sh caps [display|platform|device|graph] (what it decodes is in docs/player-plan.md)' >&2; exit 2 ;;
    esac
    curl -fsS --max-time 18 -G "$BASE/caps" ${2:+--data-urlencode "only=$2"}
    ;;
  audio-probe)
    if [[ "$#" -ne 1 ]]; then
      echo 'usage: scripts/bale-debug.sh audio-probe' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 15 "$BASE/audio-probe"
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
      echo 'usage: scripts/bale-debug.sh audio-out-test [seconds 1-30, default 5] [freq 20-20000 Hz, default 440] [channels=2|6|8]' >&2
      echo '       scripts/bale-debug.sh audio-out-test variants' >&2
      exit 2
    }
    shift
    audio_out_query=()
    if [[ "${1-}" == variants ]]; then
      shift
      audio_out_query+=(--data-urlencode "variants=1")
      # One activation and a 150 ms pause per row (about 12 s); a 2 s activation timeout stops the run.
      audio_out_max=60
      [[ "$#" -eq 0 ]] || audio_out_usage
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
      if [[ "$#" -gt 0 ]]; then
        [[ "$#" -eq 1 && "$1" =~ ^channels=(2|6|8)$ ]] || audio_out_usage
        audio_out_query+=(--data-urlencode "$1")
      fi
    fi
    curl --fail-with-body -sS --max-time "$audio_out_max" -G "$BASE/audio-out-test" "${audio_out_query[@]}"
    ;;
  delivery)
    if [[ "$#" -gt 2 || ! "${2-auto}" =~ ^(hls|hls-h264|progressive|auto)$ ]]; then
      echo 'usage: scripts/bale-debug.sh delivery [hls|hls-h264|progressive|auto]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/delivery"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/delivery" --data-urlencode "mode=$2"
    fi
    ;;
  packet-source)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|files|off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh packet-source [on|files|off]' >&2
      exit 2
    fi
    if [[ "$#" == 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/packet-source"
    else
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/packet-source" --data-urlencode "mode=$2"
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
        openat=*) [[ "$value" =~ ^(window|exact|seek|off|default)$ ]] && valid_tuning=true ;;
        demux=*) [[ "$value" =~ ^(play|shadow|packets|off|default)$ ]] && valid_tuning=true ;;
        dolbysys=*) [[ "$value" =~ ^(on|off|auto|default)$ ]] && valid_tuning=true ;;
        pcmtype=*|truehd=*|flac=*|swr=*|opus=*|vorbis=*|subpackets=*|codecpar=*|dolbylevel=*|dolbyreopen=*|alac=*|mp2=*|pcm=*) [[ "$value" =~ ^(on|off|default)$ ]] && valid_tuning=true ;;
        dolbytype=*) [[ "$value" =~ ^(1|2|3|off|default)$ ]] && valid_tuning=true ;;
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
        echo 'usage: scripts/bale-debug.sh ffmpeg-tune [decoder=auto|system|software|default] [tonemap=off|bt2390|hable|default] [colorinfo=on|off|default] [readahead=on|off|default] [readsize=16384..1048576|default] [prefetch=2..16|default] [buffer=0..5000|default] [ahead=0..64|default] [delay=0..64|default] [prio=0..2|default] [maxres=0|1|default] [dpb=0..16|default] (system video only, 0=unset) [hdr=on|off|default] (default=Automatic) [fastseek=on|off|default] [openat=window|exact|seek|off|default] [pool=stream|ffmpeg|default] [white=80..400|default] (tone-map SDR white, nits) [grain=dav1d|d3d11|off|on|default] (software video only) [threads=0..16|default] (software video decoder threads; 0=logical CPUs) [swfallback=on|off|default] [d3d12probe=on|off|default] (wrapper bale.82+ D3D12 decode support log) [switchinplace=on|off|default] (off = no in-place audio switch; on/default = release) [pcmtype=on|off|default] [dolbytype=1|2|3|off|default] [truehd=on|off|default] [flac=on|off|default] [swr=on|off|default] [opus=on|off|default] [vorbis=on|off|default] [subpackets=on|off|default] [codecpar=on|off|default] [dolbysys=on|off|auto|default] [dolbylevel=off|on|default] [demux=play|shadow|packets|off|default] [dolbyreopen=on|off|default] [startstack=0..64|default] [alac=on|off|default] [mp2=on|off|default] [pcm=on|off|default]; any order, no duplicates; no args = status; default restores release settings' >&2
        echo 'software fallback: swfallback=on decodes H.264/HEVC/VP9 past the console hardware decoder in FFmpeg software, also outside the release envelope (the claimed envelopes; 4:2:2/4:4:4 up to 30 fps; off=default), through the console stage when the route takes one; decoder=software implies it without the stage' >&2
        echo 'SDR white override: white=80..400 nits for the console tone map (stage and rav1g display pass), wrapper 2.1.0-bale.77+; wins over Settings SDR Brightness; white=default returns to the setting' >&2
        echo 'colour info override: compressed system-video colour/HDR metadata, wrapper 2.1.0-bale.26+; no decoder override required; default removes the key' >&2
        echo 'tone map override: requires decoder=auto in the same tuning and wrapper 2.1.0-bale.25+; older packages reject it without changing tuning; default removes the key' >&2
        echo 'decoder override: debug-only, next FFmpeg route only; auto=FFmpeg d3d11va or software fallback, system=system decoder, software=FFmpeg software, default=production choice; auto keeps upstream software/decode-ahead defaults' >&2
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
  overlays)
    if [[ $# -ne 1 ]]; then
      echo 'usage: scripts/bale-debug.sh overlays' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/overlays"
    ;;
  artwork-loads)
    if [[ $# -eq 2 && $2 == clear ]]; then
      curl --fail-with-body -sS --max-time 30 -X POST "$BASE/artwork-loads"
    elif [[ $# -eq 1 ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/artwork-loads"
    else
      echo 'usage: scripts/bale-debug.sh artwork-loads [clear]' >&2
      exit 2
    fi
    ;;
  mem)
    mem_usage='usage: scripts/bale-debug.sh mem [peaks-reset] | mem pressure [<MiB>|gpu <MiB>|release] (MiB 1-4096)'
    # mem pressure sends the forms the app takes: cpu or gpu = 1..4096 (no leading zero), or action=release.
    mem_mib='^[1-9][0-9]{0,3}$'
    if [[ "$#" -eq 2 && "$2" == pressure ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/mem-pressure"
    elif [[ "$#" -eq 3 && "$2" == pressure && "$3" == release ]]; then
      curl --fail-with-body -sS --max-time 30 -X POST -G "$BASE/mem-pressure" --data-urlencode 'action=release'
    elif [[ "$#" -eq 3 && "$2" == pressure && "$3" =~ $mem_mib ]] && (( $3 <= 4096 )); then
      curl --fail-with-body -sS --max-time 120 -X POST -G "$BASE/mem-pressure" --data-urlencode "cpu=$3"
    elif [[ "$#" -eq 4 && "$2" == pressure && "$3" == gpu && "$4" =~ $mem_mib ]] && (( $4 <= 4096 )); then
      curl --fail-with-body -sS --max-time 120 -X POST -G "$BASE/mem-pressure" --data-urlencode "gpu=$4"
    elif [[ "$#" -gt 2 || ( "$#" -eq 2 && "$2" != peaks-reset ) ]]; then
      echo "$mem_usage" >&2
      exit 2
    elif [[ "${2-}" == peaks-reset ]]; then
      curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/mem" --data-urlencode 'action=peaks-reset'
    else
      curl --fail-with-body -sS --max-time 5 "$BASE/mem"
    fi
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
  rust-grid)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-grid [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-grid"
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
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-detail [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-detail"
    ;;
  rust-search)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-search [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-search"
    ;;
  rust-calendar)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && "$2" != stats ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-calendar [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-calendar"
    ;;
  rust-dialogs)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats|fail-on|fail-off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-dialogs [stats|fail-on|fail-off]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-dialogs"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-dialogs?fail=${2#fail-}"
    fi
    ;;
  rust-shell)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats|fail-on|fail-off|offline-on|offline-off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-shell [stats|fail-on|fail-off|offline-on|offline-off]' >&2
      exit 2
    fi
    case "${2-stats}" in
      stats) curl --fail-with-body -sS --max-time 5 "$BASE/rust-shell" ;;
      *) curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-shell?${2%-*}=${2##*-}" ;;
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
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-home-sections [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-home-sections"
    ;;
  rust-requests)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-requests [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-requests"
    ;;
  rust-player)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(fail-on|fail-off|stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-player [fail-on|fail-off|stats]' >&2
      exit 2
    fi
    if [[ "${2-stats}" == stats ]]; then
      curl --fail-with-body -sS --max-time 5 "$BASE/rust-player"
    else
      curl --fail-with-body -sS --max-time 5 -X POST "$BASE/rust-player?mode=$2"
    fi
    ;;
  rust-profile-editor)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && "$2" != stats ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-profile-editor [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-profile-editor"
    ;;
  rust-signin)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && "$2" != stats ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-signin [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-signin"
    ;;
  rust-profiles)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(stats)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-profiles [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-profiles"
    ;;
  rust-settings)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && "$2" != stats ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-settings [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-settings"
    ;;
  rust-landing)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && "$2" != stats ) ]]; then
      echo 'usage: scripts/bale-debug.sh rust-landing [stats]' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 5 "$BASE/rust-landing"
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
      if [[ ! "$arg" =~ ^((server|outage|hang)=[0-9]{1,3}|empty-tail=[0-9]{1,2})$ ]]; then
        echo 'usage: scripts/bale-debug.sh media-fault [server=0..600] [outage=0..600] [hang=0..600] [empty-tail=0..20]' >&2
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
  storage)
    if [[ "$#" -gt 1 ]]; then
      echo 'usage: scripts/bale-debug.sh storage' >&2
      exit 2
    fi
    curl --fail-with-body -sS --max-time 20 "$BASE/storage"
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
  suboverlay)
    case "${2:-stats}" in
      stats)
        if [[ "$#" -gt 2 ]]; then
          echo 'usage: scripts/bale-debug.sh suboverlay [stats|events [N]|load <http(s)-url> [font-url...]|clear|renderer libass|ass-rs]' >&2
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
      renderer)
        if [[ "$#" -ne 3 || ! "$3" =~ ^(libass|ass-rs)$ ]]; then
          echo 'usage: scripts/bale-debug.sh suboverlay renderer libass|ass-rs' >&2
          exit 2
        fi
        curl --fail-with-body -sS --max-time 5 -X POST -G "$BASE/suboverlay" --data-urlencode "action=renderer" --data-urlencode "name=$3"
        ;;
      *)
        echo 'usage: scripts/bale-debug.sh suboverlay [stats|events [N]|load <http(s)-url> [font-url...]|clear|renderer libass|ass-rs]' >&2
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
  targets) curl -fsS "$BASE/targets" ;;
  gpu-timing)
    if [[ "$#" -gt 2 || ( "$#" -eq 2 && ! "$2" =~ ^(on|off)$ ) ]]; then
      echo 'usage: scripts/bale-debug.sh gpu-timing [on|off]' >&2
      exit 2
    fi
    if [[ "$#" -eq 1 ]]; then curl --fail-with-body -sS "$BASE/gpu-timing"
    else curl --fail-with-body -sS -X POST "$BASE/gpu-timing?mode=$2"; fi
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
    step=100 max=3400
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
  toast)
    if [[ "$#" != 2 || ! "${2:-}" =~ ^(requests|exit|version|buffering|card|card-status|sample)$ ]]; then
      echo 'usage: scripts/bale-debug.sh toast {requests|exit|version|buffering|card|card-status|sample}' >&2
      exit 2
    fi
    curl -fsS -X POST "$BASE/toast?kind=$2"
    ;;
  fault)
    if [[ "$#" == 3 && "$2" == app ]]; then
      curl -fsS -G -X POST --data-urlencode "call=$3" "$BASE/fault/app"
      exit
    fi
    if [[ "$#" != 2 || ( "${2:-}" != profiles && "${2:-}" != search && "${2:-}" != catalog && "${2:-}" != home && "${2:-}" != home-empty && "${2:-}" != requests && "${2:-}" != requests-empty && "${2:-}" != request-detail && "${2:-}" != change-account && "${2:-}" != playback ) ]]; then
      echo "usage: scripts/bale-debug.sh fault {profiles|search|catalog|home|home-empty|requests|requests-empty|request-detail|change-account|playback} | fault app 'a person'" >&2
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
      "search-request some") route=search-request/some ;;
      "search-request none") route=search-request/none ;;
      "search-request people") route=search-request/people ;;
      "search-request filter") route=search-request/filter ;;
      *)
        echo "usage: scripts/bale-debug.sh show {login|login expired|login password|servers|accounts|server|server http-warning|server discovery|profiles manage|profile create|profile edit|profile picture|profile pin|home|requests sample|search-request {some|none|people|filter}}" >&2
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
