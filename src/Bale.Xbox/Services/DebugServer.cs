#if DEBUG_SERVER
using Bale.Core.Native;
using Windows.ApplicationModel.Core;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>
/// Development-only control channel, so the app can be driven and inspected from a Linux shell
/// (scripts/bale-debug.sh) instead of a controller. Rust has the server and answers what it can (native/bale-app/src/debug_server);
/// these commands are still answered here:
///
///   GET  /stats           all active player stat rows, with [hidden] on overlay-hidden rows
///   GET  /frame-trace     software-video late deliveries with stream/GC/gap evidence
///   POST /frame-trace?action=reset  clear the active player's trace and totals
///   GET  /stats-rows      current row labels with on/off overlay state
///   POST /stats-rows?action=hide&labels=Read-ahead,Stream%20reads  hide|show|only|reset; memory only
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
///   GET  /layout          active and saved layout previews
///   POST /layout?margin=tvos|48&text=tvos|floor|default  options apply next launch; reset=1 restores defaults
///   GET  /reentry         says that nothing is left of the re-entry experiments (docs/ui-memory.md, "Home re-entry bisect")
///   GET  /mem?gc=1        managed GC heap vs app memory (with its level), held pressure, memory events; gc=1 first forces a full collection + finalizers
///   POST /mem?action=peaks-reset  reset GPU ledger peaks to current residency
///   GET  /mem-pressure    what the pressure tool holds, App memory and its level, MemoryManager events (docs/ui-memory.md, "Memory pressure")
///   POST /mem-pressure?cpu=512  hold that much more native memory (MiB 1-4096; 64 MiB blocks, committed and touched) until released;
///                         gpu=512: D3D11 textures (bale_gpu memprobe device; the first request includes its 128 MiB timing pair);
///                         action=release frees it all. Refused (409) past AppMemoryUsageLimit - 200 MiB; memory only
///   GET  /memprobe?mode=cpu|d3d11|d3d12|mixed&step=100&max=3400&cpu=1000  idle-only memory limit probe (MiB; cpu=mixed only)
///   GET  /rust-home       bale_ui's measurements (JSON), app memory and handles
///   POST /rust-home?action=open|close  the Rust Home page (RustHomePage) over the page shown, or back from it
///   GET  /gc              GC mode, playback lease, total pauses and last full-blocking/background/ephemeral collections
///   POST /gc?latency=...  batch|interactive|sustained|default; default restores the saved pre-playback mode; memory only
///   GET  /language-names  the languages, scripts and regions .NET names otherwise here than Bale's own table
///                         (native/bale-core/src/language_names_table.rs)
///   GET  /gpu-timing      stage GPU timing switch (off by default)
///   POST /gpu-timing?mode=on  stage GPU time (event queries, total upper bound) for the next playback; on|off
///   GET  /webview-test    the WebView2 comparison popup's state and video position
///   POST /webview-test?action=...  open-video|open-blank|close (DebugServer.WebViewTest.cs)
///   GET  /engine-events   bale_gpu engine notify log; ?on=1|0 logs every IMFMediaEngine event but TIMEUPDATE/PROGRESS
///                         as engine: notify / engine: error lines (memory only, default off; open and later sessions)
/// </summary>
internal sealed partial class DebugServer
{
    internal void Start()
    {
        // MemoryManager's level and limit events in the log from launch (docs/ui-memory.md, "Memory pressure").
        DebugMemoryPressure.WatchPlatform();
        Listen();
    }

    private async Task<(string Status, string Body)> RouteAsync(string method, string path, Dictionary<string, string> query, string raw)
    {
        try { return await RouteCoreAsync(method, path, query, raw); }
        catch (Exception ex) { return ("500 Internal Server Error", Failed(ex)); }
    }

    private async Task<(string Status, string Body)> RouteCoreAsync(string method, string path, Dictionary<string, string> query, string raw)
    {
        switch (method, path)
        {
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
                return await SubtitleOverlayAsync(raw);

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
                return ("200 OK", $"layout: {NoXamlMenus}\n");

            case ("POST", "/layout"):
                return ("200 OK", $"layout: {NoXamlMenus}\n");

            case ("GET", "/reentry"):
            case ("POST", "/reentry"):
                return ("200 OK", NoReentry + "\n");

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

            case ("GET", "/ui-delay"):
                if (query.Count > 1 || (query.Count == 1 && !query.ContainsKey("seconds")))
                    return ("400 Bad Request", DebugUiDelay.Usage);
                return await DebugUiDelay.MeasureAsync(query.GetValueOrDefault("seconds"));

            case ("GET", "/rust-home"):
                if (query.Count != 0) return ("400 Bad Request", RustHomeUsage);
                return await RustHomeStatsAsync();

            case ("POST", "/rust-home"):
                if (query.Count != 1 || query.GetValueOrDefault("action") is not ("open" or "close"))
                    return ("400 Bad Request", RustHomeUsage);
                return await RustHomeAsync(query["action"] == "open");

            case ("GET", "/gc"):
                if (query.Count != 0)
                    return ("400 Bad Request", GcUsage);
                return GcStatus();

            case ("POST", "/gc"):
                if (query.Count != 1 || !query.ContainsKey("latency"))
                    return ("400 Bad Request", GcUsage);
                return GcStatus(query["latency"]);

            case ("GET", "/language-names"):
                if (query.Count != 0) return ("400 Bad Request", Bale.Core.Native.DebugLanguageNames.Usage);
                return ("200 OK", await Task.Run(Bale.Core.Native.DebugLanguageNames.Differences));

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
                        inPlayer = PagesWindow.Player is not null;
                        return string.Empty;
                    });
                    if (inPlayer) return ("409 Conflict", "leave the player first\n");
                    var report = await Task.Run(() => DebugToneMapChurn.Churn(iterations, control));
                    Log.Info("debug: tone map " + report.TrimEnd());
                    return ("200 OK", report);
                }

            case ("POST", "/tonemap-bench"):
                {
                    // bale_gpu-only stage GPU time, pixel passes against compute pass, on a private device.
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
                        inPlayer = PagesWindow.Player is not null;
                        return string.Empty;
                    });
                    if (inPlayer) return ("409 Conflict", "leave the player first\n");
                    if (DebugStageGpuTiming.Enabled) return ("409 Conflict", "turn gpu-timing off first\n");
                    var benchReport = await Task.Run(() => DebugToneMapBench.Run(benchFrames));
                    foreach (var line in benchReport.Split('\n', StringSplitOptions.RemoveEmptyEntries))
                        Log.Info("debug: " + line.Trim());
                    return ("200 OK", benchReport);
                }

            default:
                // Rust says which commands there are (native/bale-app/src/debug_server/routes.rs).
                return ("404 Not Found", string.Empty);
        }
    }

    private const string NoXamlMenus = "gone: Rust draws every page, and no menu is XAML's any more";
    private const string NoReentry = "nothing to switch any more: Rust draws every page, and keeps none drawn that nobody sees";

    private static List<(Popup Popup, FrameworkElement Root)> OpenPopups() =>
        VisualTreeHelper.GetOpenPopups(Window.Current).Reverse()
            .Where(popup => popup.IsOpen && popup.IsHitTestVisible && popup.Visibility == Visibility.Visible && popup.Opacity != 0)
            .Where(popup => popup.Child is FrameworkElement)
            .Select(popup => (popup, (FrameworkElement)popup.Child)).ToList();

    internal static async Task<string> OnUiAsync(Func<string> action)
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
}
#endif
