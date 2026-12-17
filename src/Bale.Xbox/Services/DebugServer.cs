#if DEBUG_SERVER
using System.Diagnostics;
using System.Text;
using Bale.Core.Connection;
using Bale.Xbox.Controls;
using Windows.ApplicationModel.Core;
using Windows.Foundation;
using Windows.Gaming.Input;
using Windows.Networking.Sockets;
using Windows.Storage.Streams;
using Windows.UI.Core;
using Windows.UI.Input.Preview.Injection;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>
/// Development-only control channel, so the app can be driven and inspected from a Linux shell
/// (scripts/bale-debug.sh) instead of a controller. A tiny HTTP server on the LAN:
///
///   GET  /log?since=N     log lines after sequence N; the reply's first line is the next N
///   POST /press/{button}  up, down, left, right, a, b, menu, view: injected as real gamepad input
///   POST /key/{key}       a real keystroke, by VirtualKey name: Enter, Escape, Tab, Down, Back, F5...
///   POST /type?text=...   types text as real keystrokes into whatever has focus
///   GET  /focus           the focused element and its text, plus v2 landing card geometry and caption state
///   GET  /where           compact page, server version, overlays, focus, status and on-screen controls
///   POST /home            fresh Home for the active profile; clears Back/Forward history
///   POST /open?id=...&file=...  open Detail, optionally select an exact file; wait until loaded
///   POST /play?id=...&file=...&start=...  Detail's normal Play path; wait for player ready/error
///   POST /play-url?url=...&start=...&sub=N  HTTP file through the real player; no Silo session; sub= mounts embedded
///                         image subtitle stream N (FFmpeg index) through the bitmap sink (FFmpeg route only)
///   GET  /navlog?n=50     last 1–200 page, input-command and player lifecycle events
///   GET  /stats           all active player stat rows, with [hidden] on overlay-hidden rows
///   GET  /frame-trace     software-video late deliveries with stream/GC/gap evidence
///   POST /frame-trace?action=reset  clear the active player's trace and totals
///   GET  /buffering       buffering-quality controller state (mode, plan, stalls, throughput, pill)
///   POST /buffering?action=stall&ms=8000  inject a network stall into the controller (detection bypassed)
///   GET  /stats-rows      current row labels with on/off overlay state
///   POST /stats-rows?action=hide&labels=Read-ahead,Stream%20reads  hide|show|only|reset; memory only
///   GET  /wait?for=...    wait for page Detail | loaded | text ... | focus ...; timeout=8000 ms (max 15000)
///                         returns /where on success or HTTP 408 on timeout (with /where body)
///   GET  /caps            installed decoders, GPU decode profiles, HDMI/advanced color, platform, default audio mix and baseline
///                         only=video|gpu|audio|display|platform|device|graph runs one section
///   GET  /audio-probe     audio passthrough probe (docs/audio-passthrough.md): the default endpoint's mix format and
///                         exclusive-mode IsFormatSupported per IEC 61937 bitstream / PCM format (never Initialize), spatial audio
///   GET  /dts-probe?core=<url>&clips=<url1>,<url2>  one-off DTS check: bale_gpu lists Media Foundation audio decoder MFTs
///                         (per DTS subtype, then all with input subtypes) and decodes the raw DTS core file at core through any
///                         DTS MFT; each clip opens through the system MediaSource/MediaPlayer (track encodings, ~3 s muted play)
///   GET  /audio-tap       debug audio tap (DebugServer.AudioTap.cs, native/bale-gpu/include/bale_audio_tap.h): both points'
///                         state (JSON lines) and the POST effect. point=pre: the PCM the FFmpegInteropX wrapper hands to
///                         Media Foundation; point=post: bale_gpu's effect inside the media engine, after Media Foundation's
///                         own decoders (Dolby), right before the audio renderer
///   GET  /audio-tap?point=pre|post&action=arm&seconds=1..30  record the first N s from now (stops when full; ~1.5 MB per
///                         second, preallocated); action=state|stop|disarm; action=take&part=wav|log stops it and returns
///                         the WAV (audio/wav, WAVE_FORMAT_EXTENSIBLE float32, the stream's channel mask) or the JSON event log
///   POST /audio-tap?effect=on|off  insert the POST effect in every following engine open (memory only; off by default)
///   GET  /audio-out-test?seconds=5&tone=440  bale_gpu exclusive-mode output (docs/audio-passthrough.md, "Exclusive output"):
///                         a tone on front L/R, channels=2|6|8 (default 8, the console's 7.1) of 24 bits in 32, for 1-30 s, synced
///                         to a wall-clock video position, with the offload fallbacks; create/device details and path, clock
///                         drift, underruns, sync. 409 while a film plays. variants=1: Initialize variants (offload first), a fresh
///                         client per row, released without Start (nothing plays). uisounds=off: XAML UI sounds off for the run
///   GET  /playtest?url=...  muted public http(s) stream probe; seconds=3 (1–10), open timeout 8 s
///   GET  /playtest-ffmpeg?url=...  muted FFmpegInteropX probe; seconds=3 (1–60), mode=auto|software|system
///                         optional threads=0–16, 10bit=on|off, rate=0.5–2.0 (default 1), ahead=0–64, delay=0–64, prio=0–2, maxres=0|1|default, dpb=0–16|default (system video only),
///                         hdr=on|off|default (wrapper HdrSupport Enabled/Disabled; default Automatic),
///                         grain=dav1d|d3d11|off|on|default (software mode default=GPU, CPU buffers on D3D11; on/dav1d=dav1d; off=export-only; wrapper 2.1.0-bale.10+)
///   GET  /playtest-present?url=...  IMFMediaEngine rendering mode (windowless swap chain) on a full-screen panel; seconds=10 (1–60), target=bgra|fp16|rgb10, hdr=on switches HDMI to HDR10 first,
///   GET  /playtest-engine?url=...  muted IMFMediaEngine frame-server probe; seconds=3 (1–60), mode=cs|rust|rust-ffmpeg (Rust port in bale_gpu.dll; rust-ffmpeg = FFmpeg software source via engine extension),
///                                  target=bgra|fp16|rgb10 (mode=rust only, default bgra: engine output format and texture; fp16/rgb10 add the HDR readback and an hdr-range= verdict)
///   POST /ffmpeg?mode=...  next real-player attempt: policy (default)|direct (FFmpeg demux, system video, every direct mount)|off; memory only
///   GET  /delivery        current memory-only delivery override; default auto
///   POST /delivery?mode=hls  hls|progressive|auto; next attempts keep only that delivery class; restart resets
///   GET  /ffmpeg-tune     current memory-only FFmpeg overrides
///   POST /ffmpeg-tune?decoder=auto&readahead=on&readsize=65536&prefetch=8  next FFmpeg player attempt; each key accepts default
///                         optional buffer=0–5000, ahead=0–64, delay=0–64, prio=0–2, maxres=0|1|default, dpb=0–16|default (system video only)
///                         threads=0..16|default (software video decoder threads; 0/default = logical CPU count)
///                         switchinplace=on|off|default (release sets bale_audio_switch_in_place=1 on direct plays of the original and feeds same-format audio picks; off leaves it unset, no feed; on/default = release)
///                         opus=on|off|default (wrapper bale.112 bale_opus_decoder=1: Opus decoded by bale_gpu instead of FFmpeg; off/default = release, unset)
///                         vorbis=on|off|default (wrapper bale.113 bale_vorbis_decoder=1: Vorbis decoded by bale_gpu instead of FFmpeg; off/default = release, unset)
///                         dvdsub=on|off|default (wrapper bale.118 bale_sub_dvd_decoder=1: DVD subtitles decoded by bale_gpu instead of FFmpeg; off/default = release, unset)
///                         startstack=0..64|default (wrapper bale.126 bale_debug_start_stack=N: caller stacks of the first N source Starts and stream switches; 0/default = unset)
///                         demux=play|shadow|packets|off|default (play: wrapper bale.135 bale_demux=2, Matroska from the Rust demuxer; packets: bale.130 packet shadow, 2000 after open, 200 after each seek; shadow: wrapper bale.128 bale_demux=1, bale.129 bale_demux_formats=9 for Matroska + MPEG-TS: Rust demuxer shadow comparison with FFmpeg at open, logs "Bale demux:" lines; default = play in debug builds; off = release, unset)
///                         dolbysys=on|off|default (off: bale_system_decoder_dolby=0, FFmpeg decodes AC-3/E-AC-3 to PCM; on/default = release, system Dolby decoder)
///                         dolbyreopen=on|off|default (off: an unfed audio pick into Dolby on the system decoder runs the MF switch instead of the reopen; on/default = release)
///                         codecpar=on|off|default (wrapper bale.125 bale_codecpar=1: video codec parameter shadow comparison; off/default = release, unset)
///                         dvbsub=on|off|default (wrapper bale.124 bale_sub_dvb_decoder=1: DVB subtitles decoded by bale_gpu instead of FFmpeg; off/default = release, unset)
///                         alac=on|off|default (wrapper bale.117 bale_alac_decoder=1: ALAC decoded by bale_gpu instead of FFmpeg; off/default = release, unset)
///                         pcm=on|off|default (wrapper bale.122 bale_pcm_decoder=1: PCM, Blu-ray and DVD LPCM decoded by bale_gpu instead of FFmpeg; off/default = release, unset)
///                         mp2=on|off|default (wrapper bale.121 bale_mp2_decoder=1: MPEG audio Layer I/II decoded by bale_gpu instead of FFmpeg; off/default = release, unset)
///                         swr=on|off|default (wrapper bale.111 bale_swr=1: decoded audio converted by bale_gpu instead of swresample; off/default = release, unset)
///                         flac=on|off|default (release sets wrapper bale.110 bale_flac_decoder=1: FLAC decoded by bale_gpu; off leaves it unset = FFmpeg's decoder; on/default = release)
///                         truehd=on|off|default (release sets wrapper bale.108 bale_truehd_decoder=1: TrueHD decoded by bale_gpu; off leaves it unset = FFmpeg's decoder; on/default = release)
///                         pcmtype=on|off|default (release sets wrapper bale.104 bale_pcm_uniform_type=1 on direct plays of the original: decoded audio as float 48 kHz 7.1; off leaves it unset; on/default = release)
///                         dolbytype=1|2|off|default (wrapper bale.103 bale_dolby_uniform_type on direct plays of the original: 1 = AC-3 as E-AC-3, 2 = also at the largest Dolby channel count; off leaves it unset; default = release, 2)
///                         swfallback=on|off|default (H.264/HEVC/VP9 past the hardware decoder decode in FFmpeg software even outside
///                         the release envelope, through the route's console stage; decoder=software implies it without the stage;
///                         docs/software-decode.md)
///                         colorinfo=on|off|default (compressed system-video colour/HDR metadata; wrapper 2.1.0-bale.26+; no decoder override required)
///                         hdr=on|off|default (HdrSupport Enabled/Disabled/Automatic)
///                         white=80..400|default (tone-map SDR white in nits for the stage and rav1g's display pass, wrapper 2.1.0-bale.77+;
///                         wins over Settings › SDR Brightness; default returns to the setting)
///                         grain=dav1d|d3d11|off|on|default (production default=GPU, on/dav1d=dav1d; off=export-only; wrapper 2.1.0-bale.10+)
///   GET  /layout          active and saved layout previews
///   POST /layout?margin=tvos|48&text=tvos|floor|default&detail-scrim=default|art&bottom-hint=glow|ghost|off  bottom-hint is live; other options apply next launch; reset=1 restores defaults
///   GET  /overlays        card overlays: source (profile|server-default|built-in), enabled, preset, the source document,
///                         computed badge sizes for poster and wide cards (and the displayed card), and the focused card's badges per position
///   GET  /layout-check?page=auto|home|library|foryou|detail-movie|detail-series&tolerance=0..4  compare the resting layout v2 page with
///                         LayoutTokens, PASS/FAIL/MISS per check and a result line (DebugServer.LayoutCheck.cs)
///   GET  /scroll-row      the focused row or grid: title, offset (epx), card pitch, offset in cards (DebugServer.ScrollRow.cs)
///   POST /scroll-row?offset=-4..4  park it that many cards from its resting offset (non-animated; focus stays) until the next
///                         key press or action=reset; slow=1..60 walks it one card pitch in 50 ms steps over that many seconds;
///                         action=reset cancels a slow walk and returns to the resting offset
///   GET  /image-cache    show the decoded Home card cache and its byte budget
///   POST /image-cache?mode=on|off  switch the cache live
///   GET  /artwork-loads   image I/O and stream decode counts for recent page loads
///   GET  /focus-memory    show the Home entry and active Detail card memory
///   GET  /reentry         Home re-entry memory ablations, each on|off (docs/ui-memory.md, "Home re-entry bisect")
///   POST /reentry?read=off&fade=on…  change any of them (memory only; all on after a restart); reset=1 turns all on
///   GET  /mem?gc=1        managed GC heap vs app memory (with its level), held pressure, memory events; gc=1 first forces a full collection + finalizers
///   POST /mem?action=peaks-reset  reset GPU ledger peaks to current residency
///   GET  /mem-pressure    what the pressure tool holds, App memory and its level, MemoryManager events (docs/ui-memory.md, "Memory pressure")
///   POST /mem-pressure?cpu=512  hold that much more native memory (MiB 1-4096; 64 MiB blocks, committed and touched) until released;
///                         gpu=512: D3D11 textures (bale_gpu memprobe device; the first request includes its 128 MiB timing pair);
///                         action=release frees it all. Refused (409) past AppMemoryUsageLimit - 200 MiB; memory only
///   GET  /memprobe?mode=cpu|d3d11|d3d12|mixed&step=100&max=3400&cpu=1000  idle-only memory limit probe (MiB; cpu=mixed only)
///   GET  /rust-home       bale_ui's measurements (JSON), app memory and handles
///   POST /rust-home?action=open|close  the Rust Home page (RustHomePage) over the page shown, or back from it
///   GET  /rust-grid       the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-grid?mode=on|off  the grid pages RustGridPage supports drawn by native/bale-ui; kept across starts, off by default
///   GET  /rust-landing    the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-landing?mode=on|off  Home, a library's Recommended and For You drawn by native/bale-ui (RustLandingPage); kept across starts, off by default
///   GET  /rust-detail     the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-detail?mode=on|off  a movie's Detail drawn by native/bale-ui (RustDetailPage); kept across starts, off by default
///   GET  /rust-person     the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-person?mode=on|off  a person's page from the Rust Detail's Cast & Crew drawn by native/bale-ui (RustPersonPage); kept across starts, off by default
///   GET  /rust-search     the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-search?mode=on|off  the top bar's Search drawn by native/bale-ui around a XAML text field (RustSearchPage); kept across starts, off by default
///   GET  /rust-player  the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-player?mode=on|off  the player's on-screen controls drawn by native/bale-ui (video, pipeline, subtitles, stats and all actions stay C#); kept across starts, off by default
///   GET  /rust-calendar  the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-calendar?mode=on|off  the Calendar's header and day grid drawn by native/bale-ui (picker, filter menu, data and all actions stay C#); kept across starts, off by default
///   GET  /rust-shell         whether the Rust top bar is open (or down after a failed open), its tabs, menus, keys and drawing
///   POST /rust-shell?fail=on|off  on: the open Rust bar closes as failed and every open fails until off (the failure path:
///                            no bar, Back still navigates); off: the bar opens again at once; not kept across starts
///   GET  /rust-pages         whether Rust page opens are forced to fail, and the last open failure
///   POST /rust-pages?fail=on|off  on: every Search, person, grid and landing page open fails (ST-6 error state with Retry)
///                            until off; takes effect on the next open or Retry; not kept across starts
///   GET  /rust-dialogs       the switch and the open Rust dialog's JSON (buttons, focus, title, card)
///   POST /rust-dialogs?mode=on|off  plain dialogs (Sign out, Leave Bale? and other confirmations) drawn by native/bale-ui in a slot of their own; what the buttons do, Back and the focus boundary stay C#; kept across starts, off by default; applies to the next dialog opened
///   GET  /rust-home-sections  the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-home-sections?mode=on|off  Customize Home's title, pills, row cards and hint drawn by native/bale-ui (editor, panels, reset prompt, saving and all actions stay C#); kept across starts, off by default
///   GET  /rust-requests  the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-requests?mode=on|off  the Requests page's marquee, rows and states drawn by native/bale-ui (art, tint, toast, action dialog, data and all actions stay C#); kept across starts, off by default
///   GET  /rust-profile-editor  the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-profile-editor?mode=on|off  New/Edit profile and Choose a picture drawn by native/bale-ui (the page keeps its logic, name box, picture, panels and dialogs); kept across starts, off by default
///   GET  /rust-signin     the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-signin?mode=on|off  the sign-in server page drawn by native/bale-ui (MainPage keeps its logic and text boxes); kept across starts, off by default
///   GET  /rust-profiles   the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-profiles?mode=on|off  Who's watching drawn by native/bale-ui (ProfilesPage keeps its logic, PIN pad and dialogs); kept across starts, off by default
///   GET  /rust-settings   the switch, bale_ui's measurements (JSON), app memory and handles
///   POST /rust-settings?mode=on|off  SettingsPage's title, categories and rows drawn by native/bale-ui (the page keeps its logic and panels); kept across starts, off by default
///   GET  /rust-ui-trueline  the open Rust landing, grid, Detail or person page at rest as Trueline screen JSON (epx; 409 with a reason otherwise)
///   GET  /gc              GC mode, playback lease, total pauses and last full-blocking/background/ephemeral collections
///   POST /gc?latency=...  batch|interactive|sustained|default; default restores the saved pre-playback mode; memory only
///   GET  /frame-delivery  memory-only frame delivery observer mode; default native
///   POST /frame-delivery?mode=native  native|managed|off (on aliases native); next playback attempt
///   GET  /frame-log       memory-only per-sample frame log; default off
///   POST /frame-log?mode=on  on|off; next playback attempt: frame:/frame-event: bale.log lines (QPC ms clock)
///   GET  /start-budget    memory-only start-budget switches, and the current mount's budget
///   POST /start-budget?seconds=10&hang=open  seconds=1..120|default (new mounts); hang=none|open|ready (next mount only:
///                         open never finishes opening, ready never reports MediaOpened)
///   GET  /seek-watchdog   memory-only seek-watchdog switches, and the watched seek's budget
///   POST /seek-watchdog?seconds=5&hang=once  seconds=1..120|default (new seeks); hang=none|once (the next local seek
///                         is watched but never reaches the source)
///   GET  /media-fault     memory-only media faults and the Rust streams' recovery counters (native/bale-core/src/media_fault.rs)
///   POST /media-fault?outage=40  outage=0..600: every Rust media request and open body read fails as a network error for
///                         that many seconds (0 ends it), as a server that went away; empty-tail=0..20: the next HLS mount
///                         answers that many of a complete playlist's last segments itself with no media (server 4bee8f8)
///   GET  /player-backend  memory-only player switch; default engine (as in release builds)
///   POST /player-backend?mode=engine  mediaplayer (Windows MediaPlayer)|engine (IMFMediaEngine); next playback attempt
///   GET  /engine-target  memory-only engine swap-chain format override; default auto (follow output-depth policy)
///   POST /engine-target?mode=rgb10  auto|bgra|rgb10|fp16 (MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT); next engine playback attempt
///   GET  /output-depth   memory-only engine output-depth ceiling; default display (as in release builds)
///   POST /output-depth?mode=source  display|source (P010 always rgb10); next engine mount; engine-target wins
///   GET  /gpu-timing      stage GPU timing switch (off by default)
///   POST /gpu-timing?mode=on  stage GPU time (event queries, total upper bound) for the next playback; on|off
///   GET  /av1-decoder     memory-only software AV1 decoder; default rav1g, as in release; rav1g.dll packaged and usable?
///   GET  /rav1g-tune      memory-only rav1g provider knobs (fork bale.52): inflight, perf, parse; rav1g route only
///   POST /rav1g-tune?inflight=3&perf=on&parse=2&display=off  1-8 | on/frames/off | 1-2 | on/off, each also "default"; next rav1g playback attempt
///   POST /av1-decoder?mode=rav1g  dav1d|rav1g (fork GpuDecoderSampleProvider, bale_av1_decoder=1, only with a usable
///                                 rav1g.dll); next playback attempt; rav1g also starts bale_rav1g_prewarm (device +
///                                 pipeline compiles) off the UI thread
///   GET  /stream-adapter  memory-only media stream switch; default rust
///   POST /stream-adapter?mode=rust  rust (Rust range/forward-only streams + Rust WinRT streams)|pooled|builtin (C#); next playback attempt
///   GET  /av1-claim       memory-only AV1 claim; default 2160 (the release claim: rav1g's 2160p60 40 Mbps entry with a usable rav1g.dll), dav1d capped at 1080p60
///   POST /av1-claim?height=2160  1080|2160|2160-dav1d; next playback attempt; 2160 adds rav1g's 2160p60 entry only with rav1g, 2160-dav1d with dav1d too (memory tests); 1080 forces 1080p60
///   GET  /network-limits  whether the server's connection limits apply; off from the first debug play until restart
///   POST /network-limits?mode=off  on|off|default; applies to the next playback attempt
///   GET  /display-match   memory-only content frame-rate matching; default off
///   POST /display-match?mode=on  on|off; applies to the next playback attempt
///   GET  /hdr             memory-only HDR comparison mode; default off
///   POST /hdr?mode=...    pretend|off; pretend HDR10 and keep SDR output for console tone mapping
///   GET  /idle-test       the media session the input-idle tests act on (player's, else the view's)
///   POST /idle-test?action=...  display-pulse|smtc-playing|smtc-stopped (DebugServer.IdleTest.cs)
///   GET  /webview-test    the WebView2 comparison popup's state and video position
///   POST /webview-test?action=...  open-video|open-blank|close (DebugServer.WebViewTest.cs)
///   POST /seek?seconds=...&pause=true  absolute source seconds on the active player; optional pause
///   POST /playback?state=play|pause|toggle  control the active native/FFmpeg/HLS player
///   GET  /captions        in-band closed captions of the active player: the where line's Captions: (DebugServer.Captions.cs)
///   POST /captions?action=cc|cc1|cc2|cc3|cc4|off  the subtitle menu's CC row of that channel (cc = CC1) or its Off row,
///                         through the menu's own path
///   GET  /audio-track     the playing file's audio tracks: <ordinal> <language> <codec> <channels> [current]
///   GET  /audio-track?ordinal=<n>  the Audio menu's pick of that track through its own path (DebugServer.AudioTrack.cs);
///                         answers the track and local|feed|reopened|replanned|unchanged|refused; 409 without a player, 400 out of range
///   GET  /engine-events   bale_gpu engine notify log; ?on=1|0 logs every IMFMediaEngine event but TIMEUPDATE/PROGRESS
///                         as engine: notify / engine: error lines (memory only, default off; open and later sessions)
///   POST /goto?target=... focus a named or labelled control (optional #N), for setup only
///   GET  /targets         the visible, enabled tab-stop controls goto can reach
///   GET  /tree            the visible element tree with bounds and text
///   POST /fault/profiles  fail the next picker profile-list load once (Retry then uses the server)
///   POST /fault/search    fail the next title-search request once (Try again then uses the server)
///   POST /fault/catalog   fail the next Library Browse grid page load once (Clear filters / Retry then uses the server)
///   POST /fault/home      fail the next Home load once (Retry then uses the server)
///   POST /fault/home-empty  return no rows on the next Home load once (Refresh then uses the server)
///   POST /fault/requests  fail the next Requests hub load once (Retry then uses the server)
///   POST /fault/requests-empty  return no rows on the next Requests hub load once
///   POST /fault/request-detail  fail the next request-detail load once (Retry then uses the server)
///   POST /fault/playback  inject a decoder failure into the current player (one replan, then error)
///   POST /show/login      preview Login with disposable fixtures, without any network or saved-state writes
///   POST /show/login/password  preview password sign-in (submissions are local simulated failures)
///   POST /show/servers    preview Settings › Accounts (sign out / remove) on an in-memory registry
///   POST /show/accounts   preview Change Account (rail + accounts) on an in-memory registry
///   POST /show/server/http-warning  preview exact-origin HTTP consent
///   POST /show/server/discovery  preview two identity-confirmed nearby rows
///   POST /show/login/expired  preview Login with the session-expired notice
///   POST /show/server     preview manual server entry; Back returns to the signed-in page
///   POST /show/profiles/manage  preview Manage/Done and Add in a disposable household
///   POST /show/profile/create  preview Create Profile; Save only changes the fixture
///   POST /show/profile/edit  preview Edit Profile; Save and Delete only change the fixture
///   POST /show/profile/pin   preview the PIN pad over the fixture picker
///   POST /show/requests-sample  RequestsPage with built-in rows; no feed read, no card opens, Cancel/Remove send nothing
///   POST /show/home       close a disposable preview and return to the signed-in app
///
/// Only started on sideloaded builds (see App). Anyone on the LAN can reach it while it runs, so it
/// must never ship in a Store build.
/// </summary>
internal sealed partial class DebugServer
{
    public const int Port = 8790;

    private static int _failProfilesOnce;
    private static int _failSearchOnce;
    private static int _failCatalogOnce;
    private static int _homeFaultOnce;
    private static int _requestsFaultOnce;
    private static int _requestDetailFaultOnce;

    // Read-only, one-shot placeholders; these hooks cannot create/cancel/follow anything.
    internal static bool TakeRequestsEmptyOrThrow() => Interlocked.Exchange(ref _requestsFaultOnce, 0) switch
    {
        1 => throw new HttpRequestException("Injected Requests failure (fault requests)."),
        2 => true,
        _ => false,
    };

    internal static void ThrowIfRequestDetailFaulted()
    {
        if (Interlocked.Exchange(ref _requestDetailFaultOnce, 0) != 0)
            throw new HttpRequestException("Injected request-detail failure (fault request-detail).");
    }

    // TvHomeScreen.kt: exercise error/empty independently, without changing the server's libraries.
    // The newest armed Home fault wins, and only a Home load (not a library/For You load) consumes it.
    internal static bool TakeHomeEmptyOrThrow() => Interlocked.Exchange(ref _homeFaultOnce, 0) switch
    {
        1 => throw new HttpRequestException("Injected Home failure (fault home)."),
        2 => true,
        _ => false,
    };

    // Exercise TvProfileSelectionScreen.kt's error branch without making a real server unreachable.
    // Both this hook and its call site are absent when BaleDebugServer=false (DEBUG_SERVER unset).
    internal static void ThrowIfProfilesFaulted()
    {
        if (Interlocked.Exchange(ref _failProfilesOnce, 0) != 0)
        {
            throw new HttpRequestException("Injected profile-list failure (fault profiles).");
        }
    }

    // TvSearchViewModel.kt keeps people independent; fault only the next title page, not people.
    // Like the profile hook, this and its call sites disappear when BaleDebugServer=false.
    internal static void ThrowIfSearchFaulted()
    {
        if (Interlocked.Exchange(ref _failSearchOnce, 0) != 0)
        {
            throw new HttpRequestException("Injected title-search failure (fault search).");
        }
    }

    // TvLibraryDetailScreen.kt LibraryTab: exercise Retry / Clear filters without failing other grids.
    // Like the search hook, this and its call site disappear when BaleDebugServer=false.
    internal static void ThrowIfCatalogFaulted()
    {
        if (Interlocked.Exchange(ref _failCatalogOnce, 0) != 0)
        {
            throw new HttpRequestException("Injected catalog failure (fault catalog).");
        }
    }

    private readonly StreamSocketListener _listener = new();
    private InputInjector? _injector;

    public async Task StartAsync()
    {
        // MemoryManager's level and limit events in the log from launch (docs/ui-memory.md, "Memory pressure").
        DebugMemoryPressure.WatchPlatform();
        _listener.ConnectionReceived += (listener, args) => _ = HandleAsync(args.Socket);
        await _listener.BindServiceNameAsync(Port.ToString());

        // Set up injection now: the first input after InitializeGamepadInjection is otherwise lost.
        Log.Info("Debug server: " + await OnUiAsync(() =>
        {
            _injector = InputInjector.TryCreate();
            _injector?.InitializeGamepadInjection();
            return _injector is null ? "input injection unavailable" : "input injection ready";
        }));
        Log.Info($"Debug server listening on port {Port}");
    }

    private async Task HandleAsync(StreamSocket socket)
    {
        using (socket)
        {
            try
            {
                var request = await ReadRequestLineAsync(socket.InputStream);
                // The audio tap's WAV is the one binary answer (DebugServer.AudioTap.cs).
                if (await TryAudioTapWavAsync(request, socket.OutputStream)) return;
                var (status, body) = await RouteAsync(request);
                await WriteResponseAsync(socket.OutputStream, status, body);
            }
            catch (Exception ex)
            {
                // Request parsing can fail on a query containing a stream grant.
                Log.Info($"Debug server: failure 0x{unchecked((uint)ex.HResult):X8}");
            }
        }
    }

    private async Task<(string Status, string Body)> RouteAsync(string requestLine)
    {
        (string Status, string Body) response;
        try { response = await RouteCoreAsync(requestLine); }
        catch (Exception ex)
        {
            response = ("500 Internal Server Error", $"debug command failed hr=0x{unchecked((uint)ex.HResult):X8}\n");
        }
        var parts = requestLine.Split(' ');
        if (parts.Length >= 2 && Uri.TryCreate("http://bale" + parts[1], UriKind.Absolute, out var target))
        {
            var query = ParseQuery(target.Query, out _);
            await RecordCommandAsync(target.AbsolutePath.TrimEnd('/'), query, response.Status);
        }
        return response;
    }

    private async Task<(string Status, string Body)> RouteCoreAsync(string requestLine)
    {
        // "POST /press/down HTTP/1.1"
        var parts = requestLine.Split(' ');
        if (parts.Length < 2)
        {
            return ("400 Bad Request", "bad request\n");
        }

        var method = parts[0];
        var target = new Uri("http://bale" + parts[1]);
        var path = target.AbsolutePath.TrimEnd('/');
        var query = ParseQuery(target.Query, out var duplicateQueryKeys);
        if (duplicateQueryKeys && path is ("/layout" or "/layout-check" or "/scroll-row" or "/reentry" or "/open" or "/play" or "/play-url" or "/home" or "/navlog" or "/playtest-ffmpeg" or "/ffmpeg-tune" or "/delivery" or "/stats-rows" or "/frame-trace" or "/display-match" or "/network-limits" or "/rust-home" or "/rust-grid" or "/rust-landing" or "/rust-detail" or "/rust-person" or "/rust-search" or "/rust-settings" or "/rust-profiles" or "/rust-signin" or "/rust-profile-editor" or "/rust-player" or "/rust-calendar" or "/rust-requests" or "/rust-home-sections" or "/rust-dialogs" or "/rust-shell" or "/rust-pages" or "/rust-ui-trueline" or "/gc" or "/frame-delivery" or "/frame-log" or "/stream-adapter" or "/player-backend" or "/start-budget" or "/seek-watchdog" or "/media-fault" or "/captions" or "/audio-track" or "/engine-events" or "/engine-target" or "/output-depth" or "/av1-decoder" or "/rav1g-tune" or "/av1-claim" or "/memprobe" or "/mem-pressure" or "/idle-test" or "/gpu-timing" or "/audio-tap" or "/audio-out-test" or "/webview-test"))
            return ("400 Bad Request", "query keys must appear at most once\n");

        switch (method, path)
        {
            case ("GET", "/log"):
                var (lines, next) = Log.Since(long.TryParse(query.GetValueOrDefault("since"), out var since) ? since : 0);
                return ("200 OK", next + "\n" + string.Join("\n", lines) + (lines.Count > 0 ? "\n" : string.Empty));

            case ("POST", var press) when press.StartsWith("/press/", StringComparison.Ordinal):
                var button = press.Substring("/press/".Length);
                await OnUiAsync(() => Press(button));
                await Task.Delay(150);
                return ("200 OK", await OnUiAsync(DescribeFocus) + "\n");

            case ("POST", var key) when key.StartsWith("/key/", StringComparison.Ordinal):
                var result = await OnUiAsync(() => Key(key.Substring("/key/".Length)));
                await Task.Delay(150);
                return ("200 OK", result + "; " + await OnUiAsync(DescribeFocus) + "\n");

            case ("POST", "/type"):
                var typed = await OnUiAsync(() => Type(query.GetValueOrDefault("text") ?? string.Empty));
                await Task.Delay(150);
                return ("200 OK", typed + "; " + await OnUiAsync(DescribeFocus) + "\n");

            case ("GET", "/focus"):
                return ("200 OK", await OnUiAsync(() => DescribeFocus() + "\n" + DescribeFocusedCard()));

            case ("GET", "/where"):
                return ("200 OK", await OnUiAsync(DescribeWhere));

            case ("POST", "/home"):
                if (query.Count != 0) return ("400 Bad Request", "home takes no arguments\n");
                return await NavigateDebugAsync(null);

            case ("POST", "/open"):
            case ("POST", "/play"):
                if (!DebugNavigationRequest.TryParse(query, path == "/play", out var navigation))
                    return ("400 Bad Request", DebugNavigationRequest.Usage + "\n");
                if (path == "/play") DebugNetworkLimits.DebugPlayRequested();
                return await NavigateDebugAsync(navigation, path == "/play");

            case ("POST", "/play-url"):
                if (!DebugPlayUrlRequest.TryParse(query, out var urlPlayback))
                    return ("400 Bad Request", DebugPlayUrlRequest.Usage + "\n");
                return await NavigateDebugUrlAsync(urlPlayback);

            case ("GET", "/navlog"):
                if (query.Keys.Any(key => key != "n") || !DebugNavigationRequest.TryCount(query.GetValueOrDefault("n"), out var count))
                    return ("400 Bad Request", "navlog n must be 1 to 200 (default 50)\n");
                return ("200 OK", DebugNavigationHistory.Shared.Last(count));

            case ("GET", "/stats"):
                return await StatsAsync();

            case ("GET", "/frame-trace"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /frame-trace or POST /frame-trace?action=reset\n");
                return await FrameTraceAsync();

            case ("POST", "/frame-trace"):
                if (query.Keys.Any(key => key is not "action") || query.GetValueOrDefault("action") != "reset")
                    return ("400 Bad Request", "usage: GET /frame-trace or POST /frame-trace?action=reset\n");
                return await FrameTraceAsync(reset: true);

            case ("GET", "/stats-rows"):
                return await StatsRowsAsync("list", null);

            case ("POST", "/stats-rows"):
                if (query.Keys.Any(key => key is not ("action" or "labels")))
                    return ("400 Bad Request", DebugStatsRowFilter.Usage + "\n");
                return await StatsRowsAsync(query.GetValueOrDefault("action"), query.GetValueOrDefault("labels"));

            case ("GET", "/caps"):
                return ("200 OK", await DescribeCapabilitiesAsync(query.GetValueOrDefault("only")));

            case ("GET", "/audio-probe"):
                if (query.Count != 0) return ("400 Bad Request", DebugAudioProbe.Usage);
                return await DebugAudioProbe.RunAsync();

            case ("GET", "/dts-probe"):
                if (query.Keys.Any(key => key is not ("core" or "clips"))) return ("400 Bad Request", DebugDtsProbe.Usage);
                return await DebugDtsProbe.RunAsync(query.GetValueOrDefault("core"), query.GetValueOrDefault("clips"));

            case ("GET", "/audio-out-test"):
                return await AudioOutTestAsync(query);

            case ("GET" or "POST", "/audio-tap"):
                return AudioTap(method, query);

            case ("GET", "/playtest"):
                return await PlaytestAsync(query.GetValueOrDefault("url"), query.GetValueOrDefault("seconds"));

            case ("GET", "/playtest-ffmpeg"):
                return await PlaytestFfmpegAsync(query.GetValueOrDefault("url"), query.GetValueOrDefault("seconds"), query.GetValueOrDefault("mode"),
                    query.GetValueOrDefault("threads"), query.GetValueOrDefault("10bit"), query.GetValueOrDefault("rate"),
                    query.GetValueOrDefault("ahead"), query.GetValueOrDefault("delay"), query.GetValueOrDefault("prio"),
                    query.GetValueOrDefault("maxres"), query.GetValueOrDefault("dpb"), query.GetValueOrDefault("hdr"), query.GetValueOrDefault("grain"));

            case ("GET", "/playtest-engine"):
                return await PlaytestEngineAsync(query.GetValueOrDefault("url"), query.GetValueOrDefault("seconds"), query.GetValueOrDefault("mode"),
                    query.GetValueOrDefault("target"));

            case ("GET" or "POST", "/present-engine"):
                return PresentEngine(method, query);

            case ("GET", "/playtest-present"):
                return await PlaytestPresentAsync(query);

            case ("GET", "/subtest"):
                return await SubtitleProbeAsync(query.GetValueOrDefault("url"), query.GetValueOrDefault("route"), query.GetValueOrDefault("seconds"),
                    query.GetValueOrDefault("sidecar"), query.GetValueOrDefault("index"), query.GetValueOrDefault("show"));

            case ("GET", "/suboverlay"):
                if (query.Count == 1 && query.TryGetValue("events", out var eventCount))
                    return DebugSubtitleEvents.TryParseCount(eventCount, out var events)
                        ? DebugSubtitleEvents.Read(events) : ("400 Bad Request", SubtitleOverlayUsage);
                if (query.Count != 0) return ("400 Bad Request", SubtitleOverlayUsage);
                return await SubtitleOverlayStatsAsync();

            case ("POST", "/suboverlay"):
                // The raw query: font= may repeat, which the dictionary above cannot hold.
                return await SubtitleOverlayAsync(target.Query);

            case ("GET", "/captions"):
                if (query.Count != 0) return ("400 Bad Request", CaptionsUsage);
                return await CaptionsAsync(null);

            case ("POST", "/captions"):
                if (query.Count != 1 || query.GetValueOrDefault("action") is not ("cc" or "cc1" or "cc2" or "cc3" or "cc4" or "off"))
                    return ("400 Bad Request", CaptionsUsage);
                return await CaptionsAsync(query["action"]);

            case ("GET", "/audio-track"):
                return await AudioTrackAsync(query);

            case ("GET", "/engine-events"):
                if (query.Count > 1 || query.Count == 1 && query.GetValueOrDefault("on") is not ("1" or "0"))
                    return ("400 Bad Request", "usage: GET /engine-events[?on=1|0]\n");
                if (query.Count == 1)
                {
                    var notifyHr = DebugEngineEventsSwitch.Set(query["on"] == "1");
                    if (notifyHr < 0) return ("500 Internal Server Error", $"engine-events failed hr=0x{unchecked((uint)notifyHr):X8}\n");
                    Log.Info($"Debug engine-events: {(DebugEngineEventsSwitch.Enabled ? "on" : "off")}");
                }
                return ("200 OK", $"engine-events={(DebugEngineEventsSwitch.Enabled ? "on" : "off")}\n");

            case ("POST", "/ffmpeg"):
                var ffmpegMode = query.GetValueOrDefault("mode");
                if (!DebugFfmpegPlayback.TrySet(ffmpegMode))
                    return ("400 Bad Request", "mode must be policy, direct or off\n");
                Log.Info($"Debug FFmpeg mode: {ffmpegMode}; applies to the next playback attempt");
                return ("200 OK", $"FFmpeg mode: {ffmpegMode}; applies to the next playback attempt\n");

            case ("GET", "/delivery"):
                if (query.Count != 0) return ("400 Bad Request", "delivery status takes no query keys\n");
                return ("200 OK", $"Delivery mode: {DebugPlaybackDelivery.Mode}; applies to the next playback attempt\n");

            case ("POST", "/delivery"):
                var deliveryMode = query.GetValueOrDefault("mode");
                if (query.Count != 1 || !DebugPlaybackDelivery.TrySet(deliveryMode))
                    return ("400 Bad Request", "mode must be hls or auto\n");
                Log.Info($"Debug delivery mode: {deliveryMode}; applies to the next playback attempt");
                return ("200 OK", $"Delivery mode: {deliveryMode}; applies to the next playback attempt\n");

            case ("GET", "/ffmpeg-tune"):
                return ("200 OK", $"FFmpeg tuning: {DebugFfmpegInputTuning.Current.Description}; applies to the next FFmpeg player attempt\n");

            case ("POST", "/ffmpeg-tune"):
                if (!DebugFfmpegInputTuning.TrySet(query, out var tuning, out var tuningError))
                    return ("400 Bad Request", tuningError + "\n");
                return ("200 OK", $"FFmpeg tuning: {tuning.Description}; applies to the next FFmpeg player attempt\n");

            case ("GET", "/rust"):
                return ("200 OK", await Task.Run(DebugRustProbe.Run));

            case ("GET", "/asstest"):
                if (query.Count == 0)
                    return ("200 OK", await Task.Run(DebugRustProbe.RunAss));
                if (query.Count != 1 || !uint.TryParse(query.GetValueOrDefault("png"), out var assPngMs) || assPngMs > 60_000)
                    return ("400 Bad Request", "usage: GET /asstest (text report) or GET /asstest?png=0..60000 (base64 PNG of the probe script at that time in ms)\n");
                return await Task.Run(() => DebugRustProbe.RunAssPng(assPngMs)) is { } assPng
                    ? ("200 OK", assPng)
                    : ("500 Internal Server Error", "libass PNG render failed\n");

            case ("GET", "/memprobe"):
                return await MemprobeAsync(query);

            case ("GET", "/layout"):
                if (query.Count != 0) return ("400 Bad Request", "usage: GET /layout\n");
                return ("200 OK", await OnUiAsync(DebugLayoutPreview.Describe));

            case ("POST", "/layout"):
                const string layoutUsage = "usage: POST /layout?margin=tvos|48&text=tvos|floor|default&detail-scrim=default|art&bottom-hint=glow|ghost|off (any combination) or reset=1\n";
                var layout = await OnUiAsync(() => DebugLayoutPreview.TrySet(query) ? DebugLayoutPreview.Describe() : layoutUsage);
                return (layout == layoutUsage ? "400 Bad Request" : "200 OK", layout);

            case ("GET", "/overlays"):
                if (query.Count != 0) return ("400 Bad Request", "usage: GET /overlays\n");
                return ("200 OK", await OnUiAsync(Controls.CardOverlayLayer.Describe));

            case ("GET", "/layout-check"):
                return await OnUiLayoutCheckAsync(query);

            case ("GET" or "POST", "/scroll-row"):
                return await OnUiScrollRowAsync(method, query);

            case ("GET", "/image-cache"):
                if (query.Count != 0) return ("400 Bad Request", "usage: GET /image-cache\n");
                return ("200 OK", await OnUiAsync(Artwork.DescribeCardCache));

            case ("POST", "/image-cache"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", "usage: POST /image-cache?mode=on|off\n");
                return ("200 OK", await OnUiAsync(() =>
                {
                    Artwork.SetCardCacheEnabled(query["mode"] == "on");
                    return Artwork.DescribeCardCache();
                }));

            case ("GET", "/artwork-loads"):
                if (query.Count != 0) return ("400 Bad Request", "usage: GET /artwork-loads\n");
                return ("200 OK", await OnUiAsync(DebugArtworkLoads.Describe));

            case ("GET", "/focus-memory"):
                if (query.Count != 0) return ("400 Bad Request", "usage: GET /focus-memory\n");
                return ("200 OK", await OnUiAsync(() => XamlFocusRouter.DescribeMemory()
                    + (CurrentPage(out _) as DetailPage)?.DescribeFocusMemory()
                    + (CurrentPage(out _) as CalendarPage)?.DescribeFocusMemory()));

            case ("GET", "/reentry"):
                if (query.Count != 0) return ("400 Bad Request", "usage: GET /reentry\n");
                return ("200 OK", DebugReentry.Switches.Describe() + "\n");

            case ("POST", "/reentry"):
                if (!DebugReentry.Switches.TryApply(query))
                    return ("400 Bad Request", $"usage: POST /reentry?{{{DebugReentrySwitches.Names}}}=on|off or reset=1\n");
                return ("200 OK", DebugReentry.Switches.Describe() + "\n");

            case ("GET", "/mem"):
                if (query.Count > 1 || (query.Count == 1 && query.GetValueOrDefault("gc") is not "1"))
                    return ("400 Bad Request", "only gc=1 is accepted\n");
                return await MemoryAsync(query.Count == 1);

            case ("POST", "/mem"):
                if (query.Count != 1 || query.GetValueOrDefault("action") is not "peaks-reset")
                    return ("400 Bad Request", "usage: POST /mem?action=peaks-reset\n");
                return ("200 OK", DebugGpuMemory.ResetPeaks() ? "GPU ledger: peaks reset to current bytes\n" : "GPU ledger: unavailable\n");

            case ("GET" or "POST", "/mem-pressure"):
                return await MemoryPressureAsync(method, query);

            case ("GET", "/threads"):
                if (query.Count > 1 || (query.Count == 1 && !query.ContainsKey("seconds")))
                    return ("400 Bad Request", DebugThreadCpu.Usage);
                return await DebugThreadCpu.MeasureAsync(query.GetValueOrDefault("seconds"));

            case ("GET", "/net"):
                return DebugNetworkTuning.Set(query.GetValueOrDefault("rcvbuf"));
            case ("GET", "/speed"):
                return ("200 OK", DebugConnectionSpeed.Describe());
            case ("POST", "/speed"):
                return ("200 OK", await DebugConnectionSpeed.TestAsync(query.GetValueOrDefault("mode")));
            case ("POST", "/rusthttp"):
                return await DebugRustHttp.RunAsync();
            case ("POST", "/fetchbench"):
            {
                var blocks = int.TryParse(query.GetValueOrDefault("blocks"), out var benchBlocks) && benchBlocks is >= 8 and <= 256 ? benchBlocks : 48;
                var benchTarget = await OnFfmpegUiAsync(() => (CurrentPage(out _) as PlayerPage)?.DebugRangeMedia);
                return benchTarget is { } media
                    ? await DebugFetchBench.RunAsync(media.Media, media.Length, blocks)
                    : ("409 Conflict", "no original playing through a range stream\n");
            }
            case ("GET", "/rust-home"):
                if (query.Count != 0) return ("400 Bad Request", RustHomeUsage);
                return await RustHomeStatsAsync();

            case ("POST", "/rust-home"):
                if (query.Count != 1 || query.GetValueOrDefault("action") is not ("open" or "close"))
                    return ("400 Bad Request", RustHomeUsage);
                return await RustHomeAsync(query["action"] == "open");

            case ("GET", "/rust-grid"):
                if (query.Count != 0) return ("400 Bad Request", RustGridUsage);
                return await RustGridStatsAsync();

            case ("POST", "/rust-grid"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustGridUsage);
                RustGridSwitch.Enabled = query["mode"] == "on";
                return await RustGridStatsAsync();

            case ("GET", "/rust-detail"):
                if (query.Count != 0) return ("400 Bad Request", RustDetailUsage);
                return await RustDetailStatsAsync();

            case ("POST", "/rust-detail"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustDetailUsage);
                RustDetailSwitch.Enabled = query["mode"] == "on";
                return await RustDetailStatsAsync();

            case ("GET", "/rust-person"):
                if (query.Count != 0) return ("400 Bad Request", RustPersonUsage);
                return await RustPersonStatsAsync();

            case ("POST", "/rust-person"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustPersonUsage);
                RustPersonSwitch.Enabled = query["mode"] == "on";
                return await RustPersonStatsAsync();

            case ("GET", "/rust-search"):
                if (query.Count != 0) return ("400 Bad Request", RustSearchUsage);
                return await RustSearchStatsAsync();

            case ("POST", "/rust-search"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustSearchUsage);
                RustSearchSwitch.Enabled = query["mode"] == "on";
                return await RustSearchStatsAsync();

            case ("POST", "/toast"):
                return ("200 OK", await OnFfmpegUiAsync(() => PreviewToast(query.GetValueOrDefault("kind") ?? string.Empty)));
            case ("GET", "/rust-player"):
                if (query.Count != 0) return ("400 Bad Request", RustPlayerUsage);
                return await RustPlayerStatsAsync();

            case ("POST", "/rust-player"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustPlayerUsage);
                RustPlayerSwitch.Enabled = query["mode"] == "on";
                return await RustPlayerStatsAsync();

            case ("GET", "/rust-calendar"):
                if (query.Count != 0) return ("400 Bad Request", RustCalendarUsage);
                return await RustCalendarStatsAsync();

            case ("POST", "/rust-calendar"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustCalendarUsage);
                RustCalendarSwitch.Enabled = query["mode"] == "on";
                return await RustCalendarStatsAsync();

            case ("GET", "/rust-dialogs"):
                if (query.Count != 0) return ("400 Bad Request", RustDialogsUsage);
                return await RustDialogsStatsAsync();

            case ("POST", "/rust-dialogs"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustDialogsUsage);
                RustDialogsSwitch.Enabled = query["mode"] == "on";
                return await RustDialogsStatsAsync();

            case ("GET", "/rust-shell"):
                if (query.Count != 0) return ("400 Bad Request", RustShellUsage);
                return ("200 OK", await OnUiAsync(RustShellStats));

            case ("POST", "/rust-shell"):
                if (query.Count != 1 || query.GetValueOrDefault("fail") is not ("on" or "off"))
                    return ("400 Bad Request", RustShellUsage);
                return ("200 OK", await OnUiAsync(() =>
                {
                    RustBar.FailOpens = query["fail"] == "on";
                    if (RustBar.FailOpens) ShellPage.Current?.DebugFailRustBar();
                    else ShellPage.Current?.RetryRustBar();
                    return RustShellStats();
                }));


            case ("GET", "/rust-pages"):
                if (query.Count != 0) return ("400 Bad Request", RustPagesUsage);
                return ("200 OK", await OnUiAsync(RustPagesStats));

            case ("POST", "/rust-pages"):
                if (query.Count != 1 || query.GetValueOrDefault("fail") is not ("on" or "off"))
                    return ("400 Bad Request", RustPagesUsage);
                return ("200 OK", await OnUiAsync(() =>
                {
                    Bale.Xbox.Controls.RustPageFailure.FailOpens = query["fail"] == "on";
                    return RustPagesStats();
                }));

            case ("GET", "/rust-home-sections"):
                if (query.Count != 0) return ("400 Bad Request", RustHomeSectionsUsage);
                return await RustHomeSectionsStatsAsync();

            case ("POST", "/rust-home-sections"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustHomeSectionsUsage);
                RustHomeSectionsSwitch.Enabled = query["mode"] == "on";
                return await RustHomeSectionsStatsAsync();

            case ("GET", "/rust-requests"):
                if (query.Count != 0) return ("400 Bad Request", RustRequestsUsage);
                return await RustRequestsStatsAsync();

            case ("POST", "/rust-requests"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustRequestsUsage);
                RustRequestsSwitch.Enabled = query["mode"] == "on";
                return await RustRequestsStatsAsync();

            case ("GET", "/rust-profile-editor"):
                if (query.Count != 0) return ("400 Bad Request", RustProfileEditorUsage);
                return await RustProfileEditorStatsAsync();

            case ("POST", "/rust-profile-editor"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustProfileEditorUsage);
                RustProfileEditorSwitch.Enabled = query["mode"] == "on";
                return await RustProfileEditorStatsAsync();

            case ("GET", "/rust-signin"):
                if (query.Count != 0) return ("400 Bad Request", RustSignInUsage);
                return await RustSignInStatsAsync();

            case ("POST", "/rust-signin"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustSignInUsage);
                RustSignInSwitch.Enabled = query["mode"] == "on";
                return await RustSignInStatsAsync();

            case ("GET", "/rust-profiles"):
                if (query.Count != 0) return ("400 Bad Request", RustProfilesUsage);
                return await RustProfilesStatsAsync();

            case ("POST", "/rust-profiles"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustProfilesUsage);
                RustProfilesSwitch.Enabled = query["mode"] == "on";
                return await RustProfilesStatsAsync();

            case ("GET", "/rust-settings"):
                if (query.Count != 0) return ("400 Bad Request", RustSettingsUsage);
                return await RustSettingsStatsAsync();

            case ("POST", "/rust-settings"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustSettingsUsage);
                RustSettingsSwitch.Enabled = query["mode"] == "on";
                return await RustSettingsStatsAsync();

            case ("GET", "/rust-landing"):
                if (query.Count != 0) return ("400 Bad Request", RustLandingUsage);
                return await RustLandingStatsAsync();

            case ("POST", "/rust-landing"):
                if (query.Count != 1 || query.GetValueOrDefault("mode") is not ("on" or "off"))
                    return ("400 Bad Request", RustLandingUsage);
                RustLandingSwitch.Enabled = query["mode"] == "on";
                return await RustLandingStatsAsync();

            case ("GET", "/rust-ui-trueline"):
                if (query.Count != 0) return ("400 Bad Request", "usage: GET /rust-ui-trueline\n");
                return await RustTruelineAsync();

            case ("GET", "/gc"):
                if (query.Count != 0)
                    return ("400 Bad Request", GcUsage);
                return GcStatus();

            case ("POST", "/gc"):
                if (query.Count != 1 || !query.ContainsKey("latency"))
                    return ("400 Bad Request", GcUsage);
                return GcStatus(query["latency"]);

            case ("GET", "/frame-delivery"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /frame-delivery or POST /frame-delivery?mode={native|managed|off}\n");
                return ("200 OK", $"frame-delivery={DebugFrameDeliverySwitch.Mode}\n");

            case ("POST", "/frame-delivery"):
                if (query.Count != 1 || !DebugFrameDeliverySwitch.TrySet(query.GetValueOrDefault("mode")))
                    return ("400 Bad Request", "mode must be native, managed or off (on aliases native)\n");
                Log.Info($"Debug frame delivery: {DebugFrameDeliverySwitch.Mode}; applies to the next playback attempt");
                return ("200 OK", $"frame-delivery={DebugFrameDeliverySwitch.Mode}\n");

            case ("GET", "/frame-log"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /frame-log or POST /frame-log?mode={on|off}\n");
                return ("200 OK", $"frame-log={DebugFrameLogSwitch.Mode}\n");

            case ("POST", "/frame-log"):
                // DebugFrameLog: one bale.log line per sample record and engine event, t on the QPC millisecond clock.
                if (query.Count != 1 || !DebugFrameLogSwitch.TrySet(query.GetValueOrDefault("mode")))
                    return ("400 Bad Request", "mode must be on or off\n");
                Log.Info($"Debug frame log: {DebugFrameLogSwitch.Mode}; applies to the next playback attempt");
                return ("200 OK", $"frame-log={DebugFrameLogSwitch.Mode}\n");

            case ("GET", "/start-budget"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /start-budget or POST /start-budget?seconds={1..120|default}&hang={none|open|ready}\n");
                return ("200 OK", DebugStartBudget.Describe()
                    + await OnUiAsync(() => CurrentPage(out _) is PlayerPage budgetPlayer ? budgetPlayer.DebugStartBudgetState : "mount: none\n"));

            case ("POST", "/start-budget"):
                // PlayerPage.StartBudget.cs: a shorter budget and a one-shot hang, to watch a mount that never starts reach
                // the single failure replan (noPlayableTrackWithinBudget).
                // Validate both before changing either.
                if (query.Count == 0 || query.Keys.Any(key => key is not ("seconds" or "hang"))
                    || query.TryGetValue("hang", out var budgetHang) && budgetHang is not ("none" or "open" or "ready")
                    || query.TryGetValue("seconds", out var budgetSeconds) && !DebugStartBudget.TrySetBudget(budgetSeconds)
                    || budgetHang is not null && !DebugStartBudget.TrySetHang(budgetHang))
                    return ("400 Bad Request", "usage: POST /start-budget?seconds={1..120|default}&hang={none|open|ready}\n");
                Log.Info("Debug start budget: " + DebugStartBudget.Describe().TrimEnd());
                return ("200 OK", DebugStartBudget.Describe());

            case ("GET", "/seek-watchdog"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /seek-watchdog or POST /seek-watchdog?seconds={1..120|default}&hang={none|once}\n");
                return ("200 OK", DebugSeekWatchdog.Describe()
                    + await OnUiAsync(() => CurrentPage(out _) is PlayerPage watchdogPlayer ? watchdogPlayer.DebugSeekWatchdogState : "seek: none\n"));

            case ("GET", "/network-limits"):
                return ("200 OK", $"Network limits: {DebugNetworkLimits.Mode}; applies to the next playback attempt\n");

            case ("POST", "/network-limits"):
                if (query.Count != 1 || !DebugNetworkLimits.TrySet(query.GetValueOrDefault("mode")))
                    return ("400 Bad Request", "network-limits requires mode=on|off|default\n");
                return ("200 OK", $"Network limits: {DebugNetworkLimits.Mode}; applies to the next playback attempt\n");

            case ("POST", "/seek-watchdog"):
                // PlayerPage.SeekWatchdog.cs: another budget and a one-shot stuck seek, to watch the same-plan remount at
                // the target and, armed again after it, the single failure replan (softwarePipelineFailed / nativeItemFailed).
                // Validate both before changing either.
                if (query.Count == 0 || query.Keys.Any(key => key is not ("seconds" or "hang"))
                    || query.TryGetValue("hang", out var watchdogHang) && watchdogHang is not ("none" or "once")
                    || query.TryGetValue("seconds", out var watchdogSeconds) && !DebugSeekWatchdog.TrySetBudget(watchdogSeconds)
                    || watchdogHang is not null && !DebugSeekWatchdog.TrySetHang(watchdogHang))
                    return ("400 Bad Request", "usage: POST /seek-watchdog?seconds={1..120|default}&hang={none|once}\n");
                Log.Info("Debug seek watchdog: " + DebugSeekWatchdog.Describe().TrimEnd());
                return ("200 OK", DebugSeekWatchdog.Describe());

            case ("GET", "/media-fault"):
                if (query.Count != 0) return ("400 Bad Request", Bale.Core.Native.DebugMediaFault.Usage);
                return ("200 OK", Bale.Core.Native.DebugMediaFault.Apply(null));

            case ("POST", "/media-fault"):
                // A simulated server outage for every Rust media stream (retry windows, buffered HLS through an outage).
                if (!Bale.Core.Native.DebugMediaFault.TryParse(query, out var outageSeconds, out var emptyTail))
                    return ("400 Bad Request", Bale.Core.Native.DebugMediaFault.Usage);
                var faults = Bale.Core.Native.DebugMediaFault.Apply(outageSeconds, emptyTail);
                Log.Info("Debug media fault: " + faults.ReplaceLineEndings(" ").TrimEnd());
                return ("200 OK", faults);

            case ("GET", "/player-backend"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /player-backend or POST /player-backend?mode={mediaplayer|engine}\n");
                return ("200 OK", $"player-backend={DebugPlayerBackendSwitch.Mode}\n");

            case ("POST", "/player-backend"):
                if (query.Count != 1 || !DebugPlayerBackendSwitch.TrySet(query.GetValueOrDefault("mode")))
                    return ("400 Bad Request", "mode must be mediaplayer or engine\n");
                Log.Info($"Debug player backend: {DebugPlayerBackendSwitch.Mode}; applies to the next playback attempt");
                return ("200 OK", $"player-backend={DebugPlayerBackendSwitch.Mode}\n");

            case ("GET", "/engine-target"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /engine-target or POST /engine-target?mode={auto|bgra|rgb10|fp16}\n");
                return ("200 OK", $"engine-target={DebugEngineTargetSwitch.Mode}\n");

            case ("POST", "/engine-target"):
                if (query.Count != 1 || !DebugEngineTargetSwitch.TrySet(query.GetValueOrDefault("mode")))
                    return ("400 Bad Request", "mode must be bgra, rgb10 or fp16\n");
                Log.Info($"Debug engine target: {DebugEngineTargetSwitch.Mode}; applies to the next engine playback attempt");
                return ("200 OK", $"engine-target={DebugEngineTargetSwitch.Mode}\n");

            case ("GET", "/output-depth"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /output-depth or POST /output-depth?mode={display|source}\n");
                return ("200 OK", $"output-depth={DebugOutputDepthSwitch.Mode}\n");

            case ("POST", "/output-depth"):
                if (query.Count != 1 || !DebugOutputDepthSwitch.TrySet(query.GetValueOrDefault("mode")))
                    return ("400 Bad Request", "mode must be display or source\n");
                Log.Info($"Debug output depth: {DebugOutputDepthSwitch.Mode}; applies to the next engine mount");
                return ("200 OK", $"output-depth={DebugOutputDepthSwitch.Mode}\n");

            case ("GET", "/av1-decoder"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /av1-decoder or POST /av1-decoder?mode={dav1d|rav1g}\n");
                return ("200 OK", Av1DecoderStatus());

            case ("POST", "/av1-decoder"):
                if (query.Count != 1 || !DebugAv1DecoderSwitch.TrySet(query.GetValueOrDefault("mode")))
                    return ("400 Bad Request", "mode must be dav1d or rav1g\n");
                Log.Info($"Debug AV1 decoder: {DebugAv1DecoderSwitch.Mode}; applies to the next playback attempt");
                // rav1g's device and pipeline compiles start now, on the thread pool, not in the first open.
                if (DebugAv1DecoderSwitch.Mode == "rav1g") Rav1gPrewarm.Start();
                return ("200 OK", Av1DecoderStatus());

            case ("GET", "/rav1g-tune"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /rav1g-tune or POST /rav1g-tune?inflight={1-8|default}&perf={on|off|default}&parse={1|2|default}&outtex={0-64|default}&images={0-16|default}&display={on|off|default}&flush={on|off|default}\n");
                return ("200 OK", DebugRav1gTuning.Describe() + "\n");

            case ("POST", "/rav1g-tune"):
                if (query.Count == 0 || query.Keys.Any(key => key is not ("inflight" or "perf" or "parse" or "outtex" or "images" or "display" or "flush")))
                    return ("400 Bad Request", "keys: inflight=1-8, perf=on|frames|off, parse=1|2, outtex=0-64, images=0-16, display=on|off, flush=on|off (each also default)\n");
                foreach (var (key, value) in query)
                    if (!DebugRav1gTuning.TrySet(key, value))
                        return ("400 Bad Request", $"bad value for {key}; inflight=1-8, perf=on|frames|off, parse=1|2, outtex=0-64, images=0-16, display=on|off, flush=on|off (each also default)\n");
                Log.Info($"Debug {DebugRav1gTuning.Describe()}; applies to the next rav1g playback attempt");
                return ("200 OK", DebugRav1gTuning.Describe() + "\n");

            case ("GET", "/stream-adapter"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /stream-adapter or POST /stream-adapter?mode={pooled|builtin|rust}\n");
                return ("200 OK", $"stream-adapter={DebugStreamAdapterSwitch.Mode}\n");

            case ("POST", "/stream-adapter"):
                if (query.Count != 1 || !DebugStreamAdapterSwitch.TrySet(query.GetValueOrDefault("mode")))
                    return ("400 Bad Request", "mode must be rust, pooled or builtin\n");
                Log.Info($"Debug stream adapter: {DebugStreamAdapterSwitch.Mode}; applies to the next playback attempt");
                return ("200 OK", $"stream-adapter={DebugStreamAdapterSwitch.Mode}\n");

            case ("GET", "/av1-claim"):
                if (query.Count != 0)
                    return ("400 Bad Request", "usage: GET /av1-claim or POST /av1-claim?height={1080|2160|2160-dav1d}\n");
                return ("200 OK", $"av1-claim={DebugAv1ClaimSwitch.Status}\n");

            case ("POST", "/av1-claim"):
                if (query.Count != 1 || !DebugAv1ClaimSwitch.TrySet(query.GetValueOrDefault("height")))
                    return ("400 Bad Request", "height must be 1080, 2160 or 2160-dav1d\n");
                Log.Info($"Debug AV1 claim: {DebugAv1ClaimSwitch.Status}; applies to the next playback attempt");
                return ("200 OK", $"av1-claim={DebugAv1ClaimSwitch.Status}\n");

            case ("GET", "/display-match"):
                return ("200 OK", $"Display match: {DebugDisplayMatch.Mode}; applies to the next playback attempt\n");

            case ("POST", "/display-match"):
                if (query.Count != 1 || !DebugDisplayMatch.TrySet(query.GetValueOrDefault("mode")))
                    return ("400 Bad Request", "mode must be on or off\n");
                Log.Info($"Debug display match: {DebugDisplayMatch.Mode}; applies to the next playback attempt");
                return ("200 OK", $"Display match: {DebugDisplayMatch.Mode}; applies to the next playback attempt\n");

            case ("GET", "/hdr"):
                return ("200 OK", $"HDR mode: {DebugHdrPlayback.Mode}; applies to the next playback attempt\n");

            case ("POST", "/hdr"):
                var hdrMode = query.GetValueOrDefault("mode");
                if (!DebugHdrPlayback.TrySet(hdrMode))
                    return ("400 Bad Request", "mode must be pretend or off\n");
                Log.Info($"Debug HDR mode: {hdrMode}; applies to the next playback attempt");
                return ("200 OK", $"HDR mode: {hdrMode}; applies to the next playback attempt\n");

            case ("GET", "/idle-test"):
                if (query.Count != 0)
                    return ("400 Bad Request", IdleTestUsage);
                return ("200 OK", await OnUiAsync(DescribeIdleTest));

            case ("POST", "/idle-test"):
                var idleAction = query.GetValueOrDefault("action");
                if (query.Count != 1 || !IsIdleTestAction(idleAction))
                    return ("400 Bad Request", IdleTestUsage);
                Log.Info($"Debug idle test: {idleAction}");
                return ("200 OK", await OnUiAsync(() => RunIdleTest(idleAction!)));

            case ("GET", "/webview-test"):
                if (query.Count != 0)
                    return ("400 Bad Request", WebViewTestUsage);
                return ("200 OK", await OnUiTaskAsync(DescribeWebViewTestAsync));

            case ("POST", "/webview-test"):
                var webViewAction = query.GetValueOrDefault("action");
                if (query.Count != 1 || !IsWebViewTestAction(webViewAction))
                    return ("400 Bad Request", WebViewTestUsage);
                Log.Info($"Debug webview test: {webViewAction}");
                return ("200 OK", await OnUiTaskAsync(() => RunWebViewTestAsync(webViewAction!)));

            case ("POST", "/seek"):
                return await SeekPlaybackAsync(query.GetValueOrDefault("seconds"), query.GetValueOrDefault("pause"));

            case ("POST", "/playback"):
                return await ControlPlaybackAsync(query.GetValueOrDefault("state"));

            case ("GET", "/wait"):
                if (!DebugWaitCondition.TryParse(query.GetValueOrDefault("for"), query.GetValueOrDefault("timeout"), out var condition, out var error))
                    return ("400 Bad Request", error + "\n");
                return await WaitAsync(condition);

            case ("POST", "/goto"):
                var gotoStatus = "500 Internal Server Error";
                var gotoBody = await OnUiAsync(() =>
                {
                    var response = GoTo(query.GetValueOrDefault("target") ?? string.Empty);
                    gotoStatus = response.Status;
                    return response.Body;
                });
                return (gotoStatus, gotoBody);

            case ("GET", "/targets"):
                return ("200 OK", await OnUiAsync(() => DescribeTargets(FindTargets())));

            case ("GET", "/tree"):
                return ("200 OK", await OnUiAsync(DescribeTree));

            case ("POST", "/fault/profiles"):
                Interlocked.Exchange(ref _failProfilesOnce, 1);
                return ("200 OK", "next picker profile-list load will fail once; Retry will load normally\n");

            case ("POST", "/fault/search"):
                Interlocked.Exchange(ref _failSearchOnce, 1);
                return ("200 OK", "next title-search request will fail once; Try again will search normally\n");

            case ("POST", "/fault/catalog"):
                Interlocked.Exchange(ref _failCatalogOnce, 1);
                return ("200 OK", "next Library Browse grid page load will fail once; Clear filters / Retry will load normally\n");

            case ("POST", "/fault/home"):
                Interlocked.Exchange(ref _homeFaultOnce, 1);
                return ("200 OK", "next Home load will fail once; existing rows survive quiet refresh failures; Retry will load normally\n");

            case ("POST", "/fault/home-empty"):
                Interlocked.Exchange(ref _homeFaultOnce, 2);
                return ("200 OK", "next Home load will return no rows once; Refresh will load normally\n");

            case ("POST", "/fault/requests"):
                Interlocked.Exchange(ref _requestsFaultOnce, 1);
                return ("200 OK", "next Requests load will fail once; existing shelves survive; Retry will read normally\n");

            case ("POST", "/fault/requests-empty"):
                Interlocked.Exchange(ref _requestsFaultOnce, 2);
                return ("200 OK", "next Requests load will return no rows once; re-enter Requests to read normally\n");

            case ("POST", "/fault/request-detail"):
                Interlocked.Exchange(ref _requestDetailFaultOnce, 1);
                return ("200 OK", "next request-detail load will fail once; Retry will read normally\n");

            case ("GET", "/buffering"):
                var bufferingFound = false;
                var bufferingState = await OnUiAsync(() =>
                {
                    bufferingFound = CurrentPage(out _) is PlayerPage;
                    return CurrentPage(out _) is PlayerPage player ? player.DebugBuffering : "no active player\n";
                });
                return (bufferingFound ? "200 OK" : "409 Conflict", bufferingState);

            case ("POST", "/buffering"):
                // Buffering quality (PlayerPage.BufferingQuality.cs): inject a network stall into the controller.
                if (query.GetValueOrDefault("action") != "stall"
                    || !long.TryParse(query.GetValueOrDefault("ms") ?? "8000", System.Globalization.NumberStyles.None,
                        System.Globalization.CultureInfo.InvariantCulture, out var stallMs) || stallMs is < 1 or > 120_000)
                    return ("400 Bad Request", "usage: POST /buffering?action=stall&ms=1..120000 (default 8000)\n");
                var stallStatus = "409 Conflict";
                var stallBody = await OnUiAsync(() =>
                {
                    if (CurrentPage(out _) is not PlayerPage player) return "no active player\n";
                    var (stallCode, stallText) = player.DebugBufferingStall(stallMs);
                    stallStatus = stallCode;
                    return stallText;
                });
                return (stallStatus, stallBody);

            case ("GET", "/gpu-timing"):
                if (query.Count != 0) return ("400 Bad Request", "usage: GET /gpu-timing\n");
                return ("200 OK", $"gpu-timing={(DebugStageGpuTiming.Enabled ? "on" : "off")} (next playback; Stage GPU row)\n");

            case ("POST", "/gpu-timing"):
                if (query.Count != 1 || !DebugStageGpuTiming.TryParse(query.GetValueOrDefault("mode"), out _))
                    return ("400 Bad Request", "usage: POST /gpu-timing?mode=on|off\n");
                var timingFailure = DebugStageGpuTiming.Set(query.GetValueOrDefault("mode"));
                if (timingFailure is not null) return ("503 Service Unavailable", timingFailure + "\n");
                Log.Info($"debug: stage GPU timing {(DebugStageGpuTiming.Enabled ? "on" : "off")} for next playback");
                return ("200 OK", $"gpu-timing={(DebugStageGpuTiming.Enabled ? "on" : "off")} (applies to the next playback; active stage unchanged)\n");

            case ("POST", "/tonemap-debug"):
                {
                    // bale_gpu reads BALE_TONEMAP_DEBUG at each tone-map create (opens-to-failure work, 2026-11-17).
                    var flags = query.GetValueOrDefault("flags") ?? string.Empty;
                    if (query.Count > 1 || !DebugToneMapSwitches.Valid(flags))
                        return ("400 Bad Request", $"flags: comma-separated {DebugToneMapSwitches.Words}, or empty to clear\n");
                    Environment.SetEnvironmentVariable("BALE_TONEMAP_DEBUG", flags.Length == 0 ? null : flags);
                    Log.Info($"debug: tone map switches '{flags}' for the next tone-map create");
                    return ("200 OK", $"tone map switches: '{flags}' (next tone-map create)\n");
                }

            case ("POST", "/tonemap-size"):
                {
                    // The fork's display-sized tone-map output (bale.38): 0x0 clears (2026-11-17).
                    if (query.Keys.Any(key => key is not ("width" or "height"))
                        || !int.TryParse(query.GetValueOrDefault("width") ?? "0", System.Globalization.NumberStyles.None,
                            System.Globalization.CultureInfo.InvariantCulture, out var sizeWidth)
                        || !int.TryParse(query.GetValueOrDefault("height") ?? "0", System.Globalization.NumberStyles.None,
                            System.Globalization.CultureInfo.InvariantCulture, out var sizeHeight)
                        || !DebugToneMapSwitches.ValidOutputSize(sizeWidth, sizeHeight))
                        return ("400 Bad Request", "width/height: even sizes up to 7680x4320, or 0 0 to clear\n");
                    DebugToneMapSwitches.OutputWidth = sizeWidth;
                    DebugToneMapSwitches.OutputHeight = sizeHeight;
                    Log.Info($"debug: tone map output size {sizeWidth}x{sizeHeight} for the next tone-map open");
                    return ("200 OK", $"tone map output size: {sizeWidth}x{sizeHeight} (next tone-map open)\n");
                }

            case ("POST", "/tonemap-churn"):
                {
                    // bale_gpu-only opens-to-failure: no MF, no FFmpeg (2026-11-17). Never during playback.
                    var countText = query.GetValueOrDefault("n") ?? "40";
                    var control = query.GetValueOrDefault("control") == "1";
                    if (query.Keys.Any(key => key is not ("n" or "control"))
                        || !uint.TryParse(countText, System.Globalization.NumberStyles.None,
                            System.Globalization.CultureInfo.InvariantCulture, out var iterations) || iterations is 0 or > 200)
                        return ("400 Bad Request", "n: 1-200, control=1 skips the tone map\n");
                    var inPlayer = false;
                    await OnUiAsync(() =>
                    {
                        inPlayer = CurrentPage(out _) is PlayerPage;
                        return string.Empty;
                    });
                    if (inPlayer) return ("409 Conflict", "leave the player first\n");
                    var report = await Task.Run(() => DebugToneMapChurn.Churn(iterations, control));
                    Log.Info("debug: tone map " + report.TrimEnd());
                    return ("200 OK", report);
                }

            case ("POST", "/tonemap-bench"):
                {
                    // bale_gpu-only stage GPU time per NV12 dither (Bayer, R2) on a private device (2026-11-26).
                    // Never during playback, and not with stage timing on: its event queries would time the bench too.
                    var framesText = query.GetValueOrDefault("frames") ?? "60";
                    if (query.Keys.Any(key => key is not "frames")
                        || !uint.TryParse(framesText, System.Globalization.NumberStyles.None,
                            System.Globalization.CultureInfo.InvariantCulture, out var benchFrames)
                        || !DebugToneMapBench.ValidFrames(benchFrames))
                        return ("400 Bad Request", "frames: 1-240 timed applies per arm (default 60)\n");
                    var inPlayer = false;
                    await OnUiAsync(() =>
                    {
                        inPlayer = CurrentPage(out _) is PlayerPage;
                        return string.Empty;
                    });
                    if (inPlayer) return ("409 Conflict", "leave the player first\n");
                    if (DebugStageGpuTiming.Enabled) return ("409 Conflict", "turn gpu-timing off first\n");
                    var benchReport = await Task.Run(() => DebugToneMapBench.Run(benchFrames));
                    foreach (var line in benchReport.Split('\n', StringSplitOptions.RemoveEmptyEntries))
                        Log.Info("debug: " + line.Trim());
                    return ("200 OK", benchReport);
                }

            case ("POST", "/fault/change-account"):
                return ("200 OK", await OnUiAsync(() =>
                {
                    if (CurrentPage(out _) is not ChangeAccountPage account) return "open Change account first\n";
                    account.DebugShowAccountError();
                    return "account error triggered\n";
                }));
            case ("POST", "/fault/playback"):
                var injected = false;
                var playbackBody = await OnUiAsync(() =>
                {
                    injected = CurrentPage(out _) is PlayerPage player && player.DebugFailPlayback();
                    return injected ? "injected playback decoding failure; one replan, then error\n"
                        : "no active player pipeline\n";
                });
                return (injected ? "200 OK" : "409 Conflict", playbackBody);

            case ("POST", "/show/login"):
            case ("POST", "/show/login/expired"):
            case ("POST", "/show/login/password"):
            case ("POST", "/show/server"):
            case ("POST", "/show/server/http-warning"):
            case ("POST", "/show/server/discovery"):
            case ("POST", "/show/servers"):
            case ("POST", "/show/accounts"):
            case ("POST", "/show/profiles/manage"):
            case ("POST", "/show/profile/create"):
            case ("POST", "/show/profile/edit"):
            case ("POST", "/show/profile/picture"):
            case ("POST", "/show/profile/pin"):
            case ("POST", "/show/home"):
            case ("POST", "/show/requests-sample"):
                var showStatus = "200 OK";
                var showBody = await OnUiAsync(() =>
                {
                    var response = Show(path);
                    showStatus = response.Status;
                    return response.Body;
                });
                return (showStatus, showBody);

            default:
                return ("404 Not Found", "routes: GET /layout, POST /layout?margin=tvos|48&text=tvos|floor|default&detail-scrim=default|art&bottom-hint=glow|ghost|off (or reset=1), GET /layout-check?page=auto|home|library|foryou|detail-movie|detail-series&tolerance=0..4, GET /scroll-row, POST /scroll-row?offset=-4..4|slow=1..60|action=reset, GET /gpu-timing, POST /gpu-timing?mode={on|off}, GET /log?since=N, POST /press/{up|down|left|right|a|b|menu|view|lb|rb|lt|rt}, POST /key/{VirtualKey}, POST /type?text=, GET /focus, GET /where, POST /home, POST /open?id=...&file=..., POST /play?id=...&file=...&start=..., POST /play-url?url=...&start=...&sub=N, GET /navlog?n=50, GET /stats, GET /frame-trace, POST /frame-trace?action=reset, GET /stats-rows, POST /stats-rows?action={hide|show|only|reset}&labels=..., GET /caps, GET /audio-probe, GET /audio-out-test?seconds=5&tone=440, GET /audio-out-test?variants=1, GET /dts-probe?core=...&clips=...,..., GET /audio-tap?point={pre|post}&action={arm|state|stop|take|disarm}&seconds=1..30&part={wav|log}, POST /audio-tap?effect={on|off}, GET /playtest?url=...&seconds=3, GET /playtest-ffmpeg?url=...&seconds=3&mode=auto, GET /playtest-engine?url=...&seconds=3&mode=cs|rust|rust-ffmpeg&target=bgra|fp16|rgb10 (target: rust only), GET /playtest-present?url=...&seconds=10&target=bgra|fp16|rgb10&hdr=on|off, GET /present-engine, POST /present-engine?seconds=0..120, GET /rust, GET /asstest[?png=ms], POST /ffmpeg?mode={policy|off}, GET /ffmpeg-tune, POST /ffmpeg-tune?decoder={auto|system|software|default}&tonemap={off|bt2390|hable|default} (requires decoder=auto and wrapper 2.1.0-bale.25+)&colorinfo={on|off|default} (compressed system-video colour/HDR metadata; wrapper 2.1.0-bale.26+)&readahead={on|off|default}&readsize=16384..1048576&prefetch=2..16&buffer=0..5000&ahead=0..64&delay=0..64&prio=0..2&maxres=0|1&dpb=0..16&hdr=on|off|default&white=80..400 (tone-map SDR white, nits; wins over Settings SDR Brightness)&grain=dav1d|d3d11|off|on|default&threads=0..16&swfallback=on|off&d3d12probe=on|off (each key accepts default; grain default=GPU (d3d11), on/dav1d=dav1d; swfallback=on decodes H.264/HEVC/VP9 past the hardware decoder in FFmpeg software), GET /mem?gc=1, POST /mem?action=peaks-reset, GET /memprobe?mode={cpu|d3d11|d3d12|mixed}&step=100&max=3400&cpu=1000, GET /gc, POST /gc?latency={batch|interactive|sustained|default}, GET /frame-delivery, POST /frame-delivery?mode={native|managed|off}, GET /frame-log, POST /frame-log?mode={on|off}, GET /stream-adapter, POST /stream-adapter?mode={pooled|builtin|rust}, GET /player-backend, POST /player-backend?mode={mediaplayer|engine}, GET /start-budget, POST /start-budget?seconds={1..120|default}&hang={none|open|ready}, GET /seek-watchdog, POST /seek-watchdog?seconds={1..120|default}&hang={none|once}, GET /media-fault, POST /media-fault?outage={0..600}&empty-tail={0..20}, GET /av1-claim, POST /av1-claim?height={1080|2160|2160-dav1d}, GET /display-match, POST /display-match?mode={on|off}, GET /network-limits, POST /network-limits?mode={on|off|default}, GET /hdr, POST /hdr?mode={pretend|off}, GET /idle-test, POST /idle-test?action={display-pulse|smtc-playing|smtc-stopped}, GET /webview-test, POST /webview-test?action={open-video|open-blank|close}, GET /rust-home, POST /rust-home?action={open|close}, GET /rust-grid, POST /rust-grid?mode={on|off}, GET /rust-landing, POST /rust-landing?mode={on|off}, GET /rust-detail, POST /rust-detail?mode={on|off}, GET /rust-person, POST /rust-person?mode={on|off}, GET /rust-search, POST /rust-search?mode={on|off}, GET /rust-settings, POST /rust-settings?mode={on|off}, GET /rust-ui-trueline, POST /seek?seconds=...&pause=true, GET /buffering, POST /buffering?action=stall&ms=8000, POST /playback?state={play|pause|toggle}, GET /captions, POST /captions?action={cc|cc1|cc2|cc3|cc4|off}, GET /audio-track[?ordinal=N], GET /engine-events[?on=1|0], GET /wait?for={page ...|loaded|text ...|focus ...}&timeout=8000, POST /goto?target=, GET /targets, GET /tree, POST /fault/{profiles|search|catalog|home|home-empty|requests|requests-empty|request-detail|playback}, POST /show/{login|login/expired|login/password|server|server/http-warning|server/discovery|servers|profiles/manage|profile/create|profile/edit|profile/picture|profile/pin|home|requests-sample}\n");
        }
    }

    private static (string Status, string Body) Show(string path)
    {
        if (Window.Current.Content is not Frame frame || Session.Client?.IsSignedIn != true)
        {
            return ("409 Conflict", "previews require an existing signed-in session\n");
        }

        if (path == "/show/requests-sample")
        {
            CloseAuthPreview(frame, all: true);
            if (ShellPage.Current is not { } shell) return ("409 Conflict", "the shell is not open\n");
            if (!shell.OpenRequestsSample()) return ("409 Conflict", "leave the Requests page first\n");
            return ("200 OK", "Requests sample opened: built-in rows, no feed read; Select on a card and Cancel/Remove only show a toast; Back leaves\n");
        }

        if (path == "/show/home")
        {
            CloseAuthPreview(frame, all: true);
            return ("200 OK", "returned to the signed-in app; session unchanged\n");
        }

        if (path is "/show/profiles/manage" or "/show/profile/create" or "/show/profile/edit" or "/show/profile/picture" or "/show/profile/pin")
        {
            CloseAuthPreview(frame, all: true);
            var profiles = new ProfilePreview();
            var household = new ProfileNavigation(profiles,
                static value => Uri.TryCreate(value, UriKind.Absolute, out var url) ? url : null, IsPreview: true,
                StartPin: path == "/show/profile/pin");
            // Keep the fixture picker under both editors: Save/Back cannot enter the real household.
            frame.Navigate(typeof(ProfilesPage), household);
            if (path is not ("/show/profiles/manage" or "/show/profile/pin"))
            {
                var edit = path is "/show/profile/edit" or "/show/profile/picture" ? profiles.Snapshot.First(profile => profile.IsPrimary != true) : null;
                frame.Navigate(typeof(ProfileEditorPage), new ProfileEditorNavigation(household, edit));
                if (path == "/show/profile/picture") (frame.Content as ProfileEditorPage)?.ChangePicture();
            }
            return ("200 OK", "profile preview opened; Save/Delete only change this disposable household; primary PIN 1234; Back or show home returns; signed-in profile unchanged\n");
        }

        // Only disposable fixtures: even Connect, password submission, switch/remove and consent stay in memory.
        var fixture = new ConnectionPreview();
        if (path == "/show/servers")
        {
            CloseAuthPreview(frame, all: true);
            frame.Navigate(typeof(ServerListPage), fixture);
        }
        else if (path == "/show/accounts")
        {
            CloseAuthPreview(frame, all: true);
            frame.Navigate(typeof(ChangeAccountPage), new AccountsNavigation(fixture));
        }
        else
        {
            var screen = path switch
            {
                "/show/server" => ConnectionScreen.Server,
                "/show/server/http-warning" => ConnectionScreen.HttpWarning,
                "/show/server/discovery" => ConnectionScreen.Discovery,
                "/show/login/expired" => ConnectionScreen.Expired,
                "/show/login/password" => ConnectionScreen.Password,
                _ => ConnectionScreen.Login,
            };
            var request = new ConnectionNavigation(fixture, screen);
            if (frame.Content is MainPage { IsAuthPreview: true } page) page.ShowPreview(request);
            else
            {
                CloseAuthPreview(frame, all: true);
                frame.Navigate(typeof(MainPage), request);
            }
        }
        return ("200 OK", "connection preview opened; no network requests or saved-state writes; Back or show home returns\n");
    }

    internal static bool CloseAuthPreview(Frame frame, bool all = false)
    {
        var closed = false;
        while (frame.Content is MainPage { IsAuthPreview: true } or ServerListPage { IsAuthPreview: true } or ChangeAccountPage { IsAuthPreview: true }
            or ProfilesPage { IsProfilePreview: true } or ProfileEditorPage { IsProfilePreview: true }
            or ProfilePicturePage { IsProfilePreview: true })
        {
            if (!frame.CanGoBack)
            {
                // Profile previews must never re-resolve, select or persist a real profile, even without an opener.
                if (frame.Content is ProfilesPage or ProfileEditorPage or ProfilePicturePage) break;
                Session.ContinueToHome(frame);
                closed = true;
                break;
            }
            closed = true;
            frame.GoBack();
            if (!all) break;
        }
        if (closed) frame.ForwardStack.Clear();
        return closed;
    }

    /// <summary>A real gamepad press and release, so focus, XY navigation, ItemClick and Back behave exactly as with a controller.</summary>
    private string Press(string button)
    {
        var buttons = button.ToLowerInvariant() switch
        {
            "up" => GamepadButtons.DPadUp,
            "down" => GamepadButtons.DPadDown,
            "left" => GamepadButtons.DPadLeft,
            "right" => GamepadButtons.DPadRight,
            "a" or "select" => GamepadButtons.A,
            "b" or "back" => GamepadButtons.B,
            "menu" => GamepadButtons.Menu,
            "view" => GamepadButtons.View,
            "lb" => GamepadButtons.LeftShoulder,
            "rb" => GamepadButtons.RightShoulder,
            "lt" or "rt" => GamepadButtons.None,
            _ => (GamepadButtons?)null,
        };
        if (buttons is null)
        {
            return $"unknown button {button}";
        }

        if (_injector is null)
        {
            return "input injection unavailable";
        }

        // Triggers are analog: fully pulled, then released.
        var name = button.ToLowerInvariant();
        _injector.InjectGamepadInput(new InjectedInputGamepadInfo
        {
            Buttons = buttons.Value,
            LeftTrigger = name == "lt" ? 1 : 0,
            RightTrigger = name == "rt" ? 1 : 0,
        });
        _injector.InjectGamepadInput(new InjectedInputGamepadInfo());
        return "pressed";
    }

    /// <summary>A keystroke by VirtualKey name, pressed and released.</summary>
    private string Key(string name)
    {
        if (!Enum.TryParse<Windows.System.VirtualKey>(name, ignoreCase: true, out var key))
        {
            return $"unknown key {name}";
        }

        if (_injector is null)
        {
            return "input injection unavailable";
        }

        _injector.InjectKeyboardInput(new[]
        {
            new InjectedInputKeyboardInfo { VirtualKey = (ushort)key },
            new InjectedInputKeyboardInfo { VirtualKey = (ushort)key, KeyOptions = InjectedInputKeyOptions.KeyUp },
        });
        return $"key {key}";
    }

    /// <summary>Text as real Unicode keystrokes, so it reaches whatever has focus exactly like a keyboard would.</summary>
    private string Type(string text)
    {
        if (_injector is null)
        {
            return "input injection unavailable";
        }

        // One injection per character: a batch mixing Unicode keystrokes with a virtual key is rejected
        // (E_INVALIDARG), and a space only works as the Space virtual key.
        foreach (var ch in text)
        {
            var down = ch == ' '
                ? new InjectedInputKeyboardInfo { VirtualKey = (ushort)Windows.System.VirtualKey.Space }
                : new InjectedInputKeyboardInfo { ScanCode = ch, KeyOptions = InjectedInputKeyOptions.Unicode };
            var up = ch == ' '
                ? new InjectedInputKeyboardInfo { VirtualKey = (ushort)Windows.System.VirtualKey.Space, KeyOptions = InjectedInputKeyOptions.KeyUp }
                : new InjectedInputKeyboardInfo { ScanCode = ch, KeyOptions = InjectedInputKeyOptions.Unicode | InjectedInputKeyOptions.KeyUp };
            _injector.InjectKeyboardInput(new[] { down, up });
        }

        // Never echo entered credentials, including when the software keyboard owns focus.
        return $"typed {text.Length} characters";
    }

    /// <summary>
    /// The switch, Bale's check of rav1g.dll (Rav1gLibrary: without a usable library AV1 stays on dav1d at 1080p60, as in
    /// release), and the library's load line once a rav1g open tried it.
    /// </summary>
    private static string Av1DecoderStatus()
    {
        var loaded = DebugRav1gLog.Snapshot().Loaded;
        return $"av1-decoder={DebugAv1DecoderSwitch.Mode}\n"
            + $"rav1g.dll={(Rav1gLibrary.Present ? "packaged" : "missing (no release pinned in scripts/rav1g.json)")}\n"
            + $"rav1g check={Rav1gLibrary.Detail}{(Rav1gLibrary.Usable ? "" : ": AV1 stays on dav1d at 1080p60")}\n"
            + $"rav1g={loaded ?? "not loaded yet"}\n";
    }

    private static string DescribeFocus()
    {
        if (FocusManager.GetFocusedElement() is not FrameworkElement element)
        {
            return "nothing focused";
        }
#if DEBUG_SERVER
        if (element.Name == "RustShellFocus" && ShellPage.Current?.RustShellFocusText() is { } shell) return shell;
#endif

        var name = AutomationProperties.GetName(element);
        return $"{Describe(element)} text=\"{TextOf(element, 6, visibleOnly: true)}\""
            + (string.IsNullOrEmpty(name) ? string.Empty : $" name=\"{EscapeText(name)}\"");
    }

    private static string DescribeFocusedCard()
    {
        if (FocusManager.GetFocusedElement() is not DependencyObject focused
            || Ancestors(focused).OfType<RailItem>().FirstOrDefault() is not
                { ContentTemplateRoot: FrameworkElement root } item
            || !CardFocus.IsLandingRailCard(item)
            || root.FindName("Art") is not FrameworkElement art
            || root.FindName("CardSurface") is not FrameworkElement surface
            || root.FindName("FocusRing") is not Border ring
            || root.FindName("CaptionTitle") is not TextBlock title) return string.Empty;

        static string SizeOf(FrameworkElement element) => $"{Rail.Epx(element.ActualWidth)}x{Rail.Epx(element.ActualHeight)}";
        var color = title.Foreground is SolidColorBrush brush ? brush.Color.ToString() : "unknown";
        return $"card={item.Index} art={SizeOf(art)} surface={SizeOf(surface)}"
            + $" scale={Rail.Epx(art.Scale.X)}x{Rail.Epx(art.Scale.Y)} ring={SizeOf(ring)}"
            + $" ring-margin={Rail.Epx(ring.Margin.Left)} ring-opacity={Rail.Epx(ring.Opacity)}"
            + $" caption={color} marquee={CardCaptionScroll.DebugState(title)}\n";
    }

    private static async Task<(string Status, string Body)> WaitAsync(DebugWaitCondition condition)
    {
        var elapsed = Stopwatch.StartNew();
        while (true)
        {
            var matched = false;
            var summary = await OnUiAsync(() =>
            {
                matched = MatchesWait(condition);
                return matched || elapsed.ElapsedMilliseconds >= condition.TimeoutMs ? DescribeWhere() : string.Empty;
            });
            if (summary.Length > 0)
            {
                var status = summary.StartsWith("error: ", StringComparison.Ordinal) ? "500 Internal Server Error"
                    : matched ? "200 OK" : "408 Request Timeout";
                return (status, summary);
            }
            // Don't block the dispatcher: navigation, layout and loading all have to keep running.
            await Task.Delay((int)Math.Clamp(condition.TimeoutMs - elapsed.ElapsedMilliseconds, 1, 100));
        }
    }

    private static bool MatchesWait(DebugWaitCondition condition)
    {
        if (condition.Kind == "page")
            return CurrentPage(out _)?.GetType().Name.Contains(condition.Value, StringComparison.OrdinalIgnoreCase) == true;
        if (condition.Kind == "focus")
            return DescribeFocus().Contains(condition.Value, StringComparison.OrdinalIgnoreCase);
        var elements = ScreenElements(OpenPopups());
        if (condition.Kind == "loaded")
            return !PageFrame.IsTransitioning && !elements.Any(element => StatusKind(element) == "loading");
        return elements.Any(element => (element switch
        {
            TextBlock block => block.Text,
            TextBox box => box.Text,
            ContentControl { Content: string content } => content,
            _ => string.Empty,
        }).Contains(condition.Value, StringComparison.OrdinalIgnoreCase));
    }

    private static Page? CurrentPage(out ShellPage? shell)
    {
        // PageFrame retains an outgoing page in its template during fades. Frame.Content, not a
        // search for the first visual Page, is the navigation journal's current destination.
        var page = Window.Current.Content is Frame frame ? frame.Content as Page : Window.Current.Content as Page;
        shell = page as ShellPage;
        return shell?.ContentPage ?? page;
    }

    private static string DescribePage()
    {
        var page = CurrentPage(out var shell);
        var route = page switch
        {
            DetailPage detail => detail.DebugRoute,
            CatalogGridPage grid => grid.DebugRoute,
            _ => string.Empty,
        };
        var rust = (page as IRustSurface)?.RustLayer is { } layer ? "\nRust visual: " + layer.Describe() : string.Empty;
        return DebugScreenText.Compact((page?.GetType().Name ?? "none")
            + (shell is null ? string.Empty : $" tab={shell.DebugTab}")
            + (route.Length == 0 ? string.Empty : " " + route), 320) + rust;
    }

    private static string ElementName(FrameworkElement element) =>
        element.GetType().Name + (string.IsNullOrEmpty(element.Name) ? string.Empty : "#" + element.Name);

    private static List<(Popup Popup, FrameworkElement Root)> OpenPopups() =>
        VisualTreeHelper.GetOpenPopups(Window.Current).Reverse()
            .Where(popup => popup.IsOpen && popup.Visibility == Visibility.Visible && popup.Opacity != 0)
            .Where(popup => popup.Child is FrameworkElement)
            .Select(popup => (popup, (FrameworkElement)popup.Child)).ToList();

    private static IEnumerable<FrameworkElement> VisibleElements(FrameworkElement element, int depth = 0)
    {
        if (element.Visibility != Visibility.Visible || element.Opacity <= 0 || depth > 60) yield break;
        yield return element;
        if (element is PasswordBox) yield break; // Never read native/revealed credential template parts.
        if (element is PageFrame frame)
        {
            if (frame.Content is FrameworkElement page)
                foreach (var child in VisibleElements(page, depth + 1)) yield return child;
            yield break;
        }
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(element); i++)
        {
            if (VisualTreeHelper.GetChild(element, i) is FrameworkElement child)
                foreach (var descendant in VisibleElements(child, depth + 1)) yield return descendant;
        }
    }

    private static IEnumerable<DependencyObject> Ancestors(DependencyObject element)
    {
        for (DependencyObject? node = element; node is not null; node = VisualTreeHelper.GetParent(node))
            yield return node;
    }

    private static bool IsOnScreen(FrameworkElement element)
    {
        if (element.ActualWidth <= 0 || element.ActualHeight <= 0) return false;
        // A null target transforms to the window's coordinate space, including popup offsets.
        var bounds = Bounds(element, null);
        bounds.Intersect(new Rect(0, 0, Window.Current.Bounds.Width, Window.Current.Bounds.Height));
        foreach (var scroller in Ancestors(element).Skip(1).OfType<ScrollViewer>())
            bounds.Intersect(Bounds(scroller, null));
        return !bounds.IsEmpty && bounds.Width > 0 && bounds.Height > 0;
    }

    private static List<FrameworkElement> ScreenElements(List<(Popup Popup, FrameworkElement Root)> popups)
    {
        var roots = popups.Select(popup => popup.Root).ToList();
        if (Window.Current.Content is FrameworkElement root) roots.Add(root);
        return roots.SelectMany(root => VisibleElements(root)).Where(IsOnScreen).Distinct().ToList();
    }

    private static ItemsControl? ContainingList(FrameworkElement element) =>
        Ancestors(element).Skip(1).OfType<ItemsControl>().FirstOrDefault();

    private static int IndexIn(FrameworkElement element, ItemsControl list)
    {
        foreach (var node in Ancestors(element).TakeWhile(node => !ReferenceEquals(node, list)))
        {
            // XAML-declared action buttons are their own items. Native AOT list containers project
            // as ContentControl, not ListViewItem/GridViewItem; never cast them to those types.
            var index = list.Items.IndexOf(node);
            if (index < 0 && node is ContentControl content) index = list.Items.IndexOf(content.Content);
            if (index < 0 && node is FrameworkElement item) index = list.Items.IndexOf(item.DataContext);
            if (index >= 0) return index;
        }
        return -1;
    }

    private static string ControlGroup(Control control)
    {
        if (Controls.RailView.Of(control) is { } rail) return ElementName(rail);
        if (ContainingList(control) is { } list) return ElementName(list);
        var panel = Ancestors(control).Skip(1).OfType<FrameworkElement>()
            .FirstOrDefault(element => element is Panel or Border or UserControl && !string.IsNullOrEmpty(element.Name));
        return panel is null ? "page" : ElementName(panel);
    }

    private static IEnumerable<Control> VisibleControls(FrameworkElement root) =>
        // ItemsControl inherits IsTabStop, but its aggregate text is a group, not an action.
        // ListView/GridView share that base; keep their AOT-projected ContentControl items.
        VisibleElements(root).OfType<Control>()
            .Where(control => control.IsTabStop && control is not ItemsControl && IsOnScreen(control));

    private static DebugVisibleControl VisibleControl(Control control, string scope)
    {
        var text = TextOf(control, 3, visibleOnly: true);
        if (string.IsNullOrWhiteSpace(text)) text = AutomationProperties.GetName(control) ?? string.Empty;
        if (string.IsNullOrWhiteSpace(text) && control is ContentControl { Content: string content }) text = content;
        var rail = Controls.RailView.Of(control);
        var list = rail is null ? ContainingList(control) : null;
        var index = rail is not null ? rail.IndexAtSource(control) ?? -1 : list is null ? -1 : IndexIn(control, list);
        var selected = index >= 0 && list is ListViewBase selection && selection.SelectedItems.Contains(list.Items[index]);
        return new DebugVisibleControl(scope + ControlGroup(control),
            ElementName(control) + (text.Length == 0 ? string.Empty : $" \"{EscapeText(DebugScreenText.Compact(text, 100))}\""),
            Focused: ReferenceEquals(FocusManager.GetFocusedElement(), control),
            Checked: control is ToggleButton { IsChecked: true } or ToggleSwitch { IsOn: true } or ToggleMenuFlyoutItem { IsChecked: true },
            Selected: selected, Disabled: !control.IsEnabled);
    }

    private static string? StatusKind(FrameworkElement element)
    {
        // B.4 Loading replaced the platform rings: an active mark, a shown placeholder and the player's buffering bar.
        if (element.Name == "BufferingScreen" || element.Name == "ScrubberBufferingSlot")
            return element.Visibility == Visibility.Visible ? "loading" : null;
        if (element is BaleLoadingMark mark) return mark.IsActive && mark.Visibility == Visibility.Visible ? "loading" : null;
        if (element is SkeletonPlaceholder placeholder) return placeholder.Visibility == Visibility.Visible ? "loading" : null;
        var name = element.Name ?? string.Empty;
        if (name.Contains("Error", StringComparison.OrdinalIgnoreCase)) return "error";
        if (name.Contains("Empty", StringComparison.OrdinalIgnoreCase)) return "empty";
        if (name.Contains("Loading", StringComparison.OrdinalIgnoreCase)) return "loading";
        return null;
    }

    private static string DescribeWhere()
    {
        var builder = new StringBuilder("Page: " + DescribePage() + "\n");
        builder.Append("Server: ").Append(Session.ServerVersion ?? "unknown").Append('\n');
        if (CurrentPage(out _) is PlayerPage player)
        {
            builder.Append("Player: ").Append(player.DebugPlayback).Append('\n');
            builder.Append("HDR output: ").Append(player.DebugHdrOutput).Append('\n');
            builder.Append("Stats: visible=").Append(player.DebugStatsVisible ? "true" : "false");
            foreach (var (label, value) in player.DebugStatsRows)
                builder.Append(" | ").Append(label).Append('=').Append(EscapeText(value));
            builder.Append('\n');
            builder.Append("Player error: \"").Append(EscapeText(DebugScreenText.Compact(player.DebugError))).Append("\"\n");
            builder.Append("Skip markers: ").Append(player.DebugSkipMarkers).Append('\n');
            builder.Append("Captions: ").Append(player.DebugCaptions).Append('\n');
        }
        var popups = OpenPopups();
        builder.Append(popups.Count == 0 ? "Overlays: none\n" : "Overlays:\n");
        foreach (var (popup, root) in popups.Take(8))
        {
            var presenter = VisibleElements(root).FirstOrDefault(element => element is ContentDialog or FlyoutPresenter or MenuFlyoutPresenter) ?? root;
            var title = presenter is ContentDialog { Title: string dialogTitle } ? dialogTitle : TextOf(presenter, 3, visibleOnly: true);
            builder.Append("  ").Append(ElementName(popup)).Append(" / ").Append(ElementName(presenter))
                .Append(" title=\"").Append(EscapeText(DebugScreenText.Compact(title))).Append("\"\n");
        }
        if (popups.Count > 8) builder.Append($"  +{popups.Count - 8} more\n");
        builder.Append("Focus: ").Append(DebugScreenText.Compact(DescribeFocus(), 320));
        if (FocusManager.GetFocusedElement() is FrameworkElement focus)
        {
            // A Rust page's focus is inside its host: its name, as Narrator hears it.
            if (focus is Controls.RustGridHost { FocusedName: { Length: > 0 } rustName })
                builder.Append(" rust=\"").Append(EscapeText(DebugScreenText.Compact(rustName))).Append('"');
            // A rail view's card (Home rows on the rail model) is item i of its row, not of the page's Rows list around it.
            else if (Controls.RailView.Of(focus) is { } rail)
            {
                var index = rail.IndexAtSource(focus) ?? -1;
                builder.Append($" in {ElementName(rail)} {(index < 0 ? "?" : (index + 1).ToString())}/{rail.Count}");
            }
            else if (ContainingList(focus) is { } list)
            {
                var index = IndexIn(focus, list);
                builder.Append($" in {ElementName(list)} {(index < 0 ? "?" : (index + 1).ToString())}/{list.Items.Count}");
            }
        }
        builder.Append('\n');

        var statuses = new List<string>();
        var statusRoots = new Dictionary<DependencyObject, string>();
        foreach (var element in ScreenElements(popups))
        {
            if (StatusKind(element) is not { } kind
                || Ancestors(element).Skip(1).Any(parent => statusRoots.GetValueOrDefault(parent) == kind)) continue;
            statusRoots[element] = kind;
            statuses.Add($"{kind}: {ElementName(element)} \"{EscapeText(DebugScreenText.Compact(TextOf(element, 4, visibleOnly: true)))}\""
                + (element is BaleLoadingMark or SkeletonPlaceholder || element.Name is "BufferingScreen" or "ScrubberBufferingSlot" ? " [active]" : string.Empty));
        }
        builder.Append(statuses.Count == 0 ? "Status: none\n" : "Status:\n");
        foreach (var status in statuses.Take(12)) builder.Append("  ").Append(status).Append('\n');
        if (statuses.Count > 12) builder.Append($"  +{statuses.Count - 12} more\n");

        // While a popup owns input, don't offer the background page's inaccessible controls.
        var controls = new List<DebugVisibleControl>();
        if (popups.Count > 0)
        {
            foreach (var (_, root) in popups)
                controls.AddRange(VisibleControls(root)
                    .Select(control => VisibleControl(control, "popup " + ElementName(root) + "/")));
        }
        else if (Window.Current.Content is FrameworkElement windowRoot)
        {
            controls.AddRange(VisibleControls(windowRoot)
                .Select(control => VisibleControl(control, string.Empty)));
        }
        return builder.Append(DebugScreenText.Visible(controls)).ToString();
    }

    private static (string Status, string Body) GoTo(string target)
    {
        var occurrence = 1;
        var suffix = target.LastIndexOf('#');
        if (suffix >= 0 && int.TryParse(target.Substring(suffix + 1), out var index))
        {
            target = target.Substring(0, suffix);
            occurrence = index;
        }

        if (string.IsNullOrWhiteSpace(target) || occurrence < 1)
        {
            return ("400 Bad Request", "target is required; an optional #N must be 1-based\n");
        }

        var candidates = FindTargets();
        var matches = new List<(Control Control, FrameworkElement Root)>();
        var tier = int.MaxValue;
        foreach (var candidate in candidates)
        {
            var matchTier = MatchTier(candidate.Control, target);
            if (matchTier == 0 || matchTier > tier)
            {
                continue;
            }

            if (matchTier < tier)
            {
                tier = matchTier;
                matches.Clear();
            }

            matches.Add(candidate);
        }

        if (occurrence > matches.Count)
        {
            var detail = matches.Count == 0 ? "no matches" : $"tier={tier} matches={matches.Count}";
            var near = candidates.OrderByDescending(candidate => NearScore(candidate.Control, target)).Take(20);
            return ("404 Not Found", $"no match for target=\"{EscapeText(target)}\" #{occurrence}; {detail}\nnear targets:\n" + DescribeTargets(near));
        }

        var chosen = matches[occurrence - 1].Control;
        var focused = chosen.Focus(FocusState.Keyboard);
        // Rail.OnGettingFocus sends focus entering a rail from outside to its remembered item. goto is
        // for setup, so focus again: now coming from inside the rail, the second request isn't redirected.
        var retried = !FocusIsWithin(chosen);
        if (retried) focused = chosen.Focus(FocusState.Keyboard);
        var redirected = !FocusIsWithin(chosen);

        var tierName = tier switch { 1 => "x:Name", 2 => "automation name", 3 => "text", _ => "substring" };
        var note = redirected ? "; redirected" : retried ? "; entered rail, refocused" : string.Empty;
        return (redirected ? "409 Conflict" : "200 OK", $"tier={tier} ({tierName}) matches={matches.Count} match={occurrence} chosen={Describe(chosen)} focus={focused}{note}; {DescribeFocus()}\n");
    }

    private static bool FocusIsWithin(DependencyObject target)
    {
        for (var node = FocusManager.GetFocusedElement() as DependencyObject; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (ReferenceEquals(node, target)) return true;
        }

        return false;
    }

    private static int MatchTier(Control control, string target)
    {
        if (string.Equals(control.Name, target, StringComparison.OrdinalIgnoreCase))
        {
            return 1;
        }

        var automationName = AutomationProperties.GetName(control) ?? string.Empty;
        if (string.Equals(automationName, target, StringComparison.OrdinalIgnoreCase))
        {
            return 2;
        }

        var text = TextOf(control, 6);
        var texts = TextsOf(control, int.MaxValue);
        if (string.Equals(text, target, StringComparison.OrdinalIgnoreCase)
            || texts.Any(value => string.Equals(value, target, StringComparison.OrdinalIgnoreCase)))
        {
            return 3;
        }

        return automationName.Contains(target, StringComparison.OrdinalIgnoreCase)
            || text.Contains(target, StringComparison.OrdinalIgnoreCase)
            || texts.Any(value => value.Contains(target, StringComparison.OrdinalIgnoreCase)) ? 4 : 0;
    }

    private static List<(Control Control, FrameworkElement Root)> FindTargets()
    {
        var targets = new List<(Control Control, FrameworkElement Root)>();
        var window = Window.Current;
        if (window.Content is FrameworkElement root)
        {
            CollectTargets(root, root, 0, targets);
        }

        foreach (var popup in VisualTreeHelper.GetOpenPopups(window))
        {
            if (popup.Visibility == Visibility.Visible && popup.Opacity != 0 && popup.Child is FrameworkElement popupRoot)
            {
                // Popup children live outside Window.Content's tree; their bounds use the popup root.
                CollectTargets(popupRoot, popupRoot, 0, targets);
            }
        }

        return targets;
    }

    private static void CollectTargets(FrameworkElement element, FrameworkElement root, int depth, List<(Control Control, FrameworkElement Root)> targets)
    {
        if (element.Visibility != Visibility.Visible || element.Opacity == 0 || depth > 60)
        {
            return;
        }

        if (element is Control { IsEnabled: true, IsTabStop: true, ActualWidth: > 0, ActualHeight: > 0 } control)
        {
            targets.Add((control, root));
        }

        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(element); i++)
        {
            if (VisualTreeHelper.GetChild(element, i) is FrameworkElement child)
            {
                CollectTargets(child, root, depth + 1, targets);
            }
        }
    }

    private static string DescribeTargets(IEnumerable<(Control Control, FrameworkElement Root)> targets)
    {
        var builder = new StringBuilder();
        foreach (var (control, root) in targets)
        {
            if (builder.Length > 400_000)
            {
                break;
            }

            var bounds = Bounds(control, root);
            builder.Append(Describe(control).Replace("\r", "\\r").Replace("\n", "\\n"))
                .Append($" [{bounds.X:0},{bounds.Y:0} {bounds.Width:0}x{bounds.Height:0}]");
            var automationName = AutomationProperties.GetName(control);
            if (!string.IsNullOrEmpty(automationName))
            {
                builder.Append($" automation=\"{EscapeText(automationName)}\"");
            }

            builder.Append($" text=\"{EscapeText(TextOf(control, 6))}\"\n");
        }

        return builder.ToString();
    }

    private static int NearScore(Control control, string target)
    {
        int Score(string value)
        {
            if (value.Length == 0)
            {
                return 0;
            }

            if (value.Contains(target, StringComparison.OrdinalIgnoreCase) || target.Contains(value, StringComparison.OrdinalIgnoreCase))
            {
                return Math.Min(value.Length, target.Length);
            }

            var prefix = 0;
            while (prefix < Math.Min(value.Length, target.Length)
                && string.Compare(value, prefix, target, prefix, 1, StringComparison.OrdinalIgnoreCase) == 0)
            {
                prefix++;
            }

            return prefix;
        }

        return Math.Max(Score(control.Name ?? string.Empty),
            Math.Max(Score(AutomationProperties.GetName(control) ?? string.Empty), Score(TextOf(control, 6))));
    }

    private static string EscapeText(string text) =>
        text.Replace("\\", "\\\\").Replace("\"", "\\\"").Replace("\r", "\\r").Replace("\n", "\\n");

    private static string DescribeTree()
    {
        var builder = new StringBuilder();
        if (Window.Current.Content is FrameworkElement root)
        {
            Walk(root, root, 0, builder);
        }

        return builder.ToString();
    }

    private static void Walk(FrameworkElement element, FrameworkElement root, int depth, StringBuilder builder)
    {
        if (element.Visibility != Visibility.Visible || element.Opacity == 0 || depth > 60 || builder.Length > 400_000)
        {
            return;
        }

        var text = element is TextBlock block && !string.IsNullOrWhiteSpace(block.Text) ? $" \"{block.Text}\"" : string.Empty;
        var bounds = Bounds(element, root);
        builder.Append(' ', depth * 2).Append(Describe(element)).Append($" [{bounds.X:0},{bounds.Y:0} {bounds.Width:0}x{bounds.Height:0}]").Append(text).Append('\n');
        if (element is PasswordBox) return; // Do not inspect native/revealed credential template parts.
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(element); i++)
        {
            if (VisualTreeHelper.GetChild(element, i) is FrameworkElement child)
            {
                Walk(child, root, depth + 1, builder);
            }
        }
    }

    private static string Describe(FrameworkElement element)
    {
        var name = string.IsNullOrEmpty(element.Name) ? string.Empty : $"#{element.Name}";
        var content = element is ContentControl { Content: { } value and not UIElement } ? $" content={value}" : string.Empty;
        var focus = element is Control { FocusState: not FocusState.Unfocused } ? " (focused)" : string.Empty;
        return $"{element.GetType().Name}{name}{content}{focus}";
    }

    /// <summary>The first few TextBlock texts under an element, joined: what a person would read on it.</summary>
    private static string TextOf(DependencyObject element, int limit, bool visibleOnly = false) => string.Join(" | ", TextsOf(element, limit, visibleOnly));

    private static List<string> TextsOf(DependencyObject element, int limit, bool visibleOnly = false)
    {
        if (visibleOnly && element is FrameworkElement root)
        {
            // Focus/text inspection can start midway down a tree, beneath a hidden ancestor.
            if (Ancestors(root).OfType<UIElement>().Any(ancestor => ancestor.Visibility != Visibility.Visible
                || ancestor.Opacity <= 0 || ancestor is PasswordBox)) return [];
            return VisibleElements(root).OfType<TextBlock>().Where(block => IsOnScreen(block) && !string.IsNullOrWhiteSpace(block.Text))
                .Select(block => block.Text).Take(limit).ToList();
        }
        var texts = new List<string>();
        void Collect(DependencyObject node)
        {
            if (texts.Count >= limit || node is PasswordBox)
            {
                return;
            }

            if (node is TextBlock { Text.Length: > 0 } block)
            {
                texts.Add(block.Text);
            }

            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
            {
                Collect(VisualTreeHelper.GetChild(node, i));
            }
        }

        Collect(element);
        return texts;
    }

    private static Rect Bounds(FrameworkElement element, FrameworkElement? root)
    {
        try
        {
            return element.TransformToVisual(root).TransformBounds(new Rect(0, 0, element.ActualWidth, element.ActualHeight));
        }
        catch (ArgumentException)
        {
            return Rect.Empty;
        }
    }

    private static async Task<string> OnUiAsync(Func<string> action)
    {
        var done = new TaskCompletionSource<string>();
        await CoreApplication.MainView.CoreWindow.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            try
            {
                done.SetResult(action());
            }
            catch (Exception ex)
            {
                done.SetResult($"error: {ex.Message}");
            }
        });
        return await done.Task;
    }

    private static async Task<string> ReadRequestLineAsync(IInputStream input)
    {
        using var reader = new DataReader(input) { InputStreamOptions = InputStreamOptions.Partial };
        var text = new StringBuilder();
        while (!text.ToString().Contains("\r\n\r\n") && text.Length < 16_384)
        {
            var read = await reader.LoadAsync(1024);
            if (read == 0)
            {
                break;
            }

            text.Append(reader.ReadString(read));
        }

        reader.DetachStream();
        var all = text.ToString();
        var end = all.IndexOf("\r\n", StringComparison.Ordinal);
        return end < 0 ? all : all.Substring(0, end);
    }

    private static async Task WriteResponseAsync(IOutputStream output, string status, string body)
    {
        var bytes = Encoding.UTF8.GetBytes(body);
        var header = Encoding.ASCII.GetBytes(
            $"HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {bytes.Length}\r\nConnection: close\r\n\r\n");
        using var writer = new DataWriter(output);
        writer.WriteBytes(header);
        writer.WriteBytes(bytes);
        await writer.StoreAsync();
        await writer.FlushAsync();
        writer.DetachStream();
    }

    private static Dictionary<string, string> ParseQuery(string query, out bool duplicateKeys)
    {
        var values = new Dictionary<string, string>();
        duplicateKeys = false;
        foreach (var pair in query.TrimStart('?').Split(new[] { '&' }, StringSplitOptions.RemoveEmptyEntries))
        {
            var split = pair.Split(new[] { '=' }, 2);
            var key = Uri.UnescapeDataString(split[0]);
            if (values.ContainsKey(key)) duplicateKeys = true;
            values[key] = split.Length > 1 ? Uri.UnescapeDataString(split[1].Replace('+', ' ')) : string.Empty;
        }

        return values;
    }
}
#endif
