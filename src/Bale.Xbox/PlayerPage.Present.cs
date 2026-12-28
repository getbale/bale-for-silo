#if DEBUG_SERVER
using System.Runtime.InteropServices;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Storage.Streams;
using System.Globalization;
using Windows.System;
using Windows.UI.Core;
using Windows.UI.Xaml;

namespace Bale.Xbox;

/// <summary>
/// Debug: `present-engine` hands this mount's routed source to IMFMediaEngine (DebugEnginePresent)
/// instead of MediaPlayer, records the report, then leaves. It runs after routing, so it plays what
/// Bale would: the FFmpegInteropX source (tone map on SDR, Dolby Vision profile 8 base layer, software
/// decode) through the engine extension, or the authenticated stream through Windows' own reader for
/// direct play. HDMI was already set up by the mount like any playback.
/// </summary>
public sealed partial class PlayerPage
{
    private async Task PresentThroughEngineAsync(Mount media, string mime, int seconds, PlaybackPlan plan)
    {
        var present = DebugPresentEngineSwitch.Mode != "frames";
        var frameRate = PlaybackStats.FromPlan(plan).FrameRate is { } fps && double.IsFinite(fps) && fps > 0 ? fps : 0;
        var route = media.Route;
        if (DebugPresentEngineSwitch.Mode == "player")
        {
            await StartEnginePlayerAsync(media, mime);
            return;
        }
        var routeText = RouteText(media);
        var report = $"Library playback through the engine ({(present ? "rendering mode" : "frame-server, decoded frames counted")}; route {routeText}; {mime}; "
            + $"plan frame rate {(frameRate > 0 ? frameRate.ToString("0.###", System.Globalization.CultureInfo.InvariantCulture) : "unknown")})\n";
        // The output guard would replan this attempt from the engine's frames; the probe owns the mount now.
        media.VideoOutputGuard?.Dispose();
        media.VideoOutputGuard = null;
        var host = new DebugEnginePresent();
        var owned = new List<nint>();
        try
        {
            Log.Info("player: present-engine start");
            if (present) report += await host.OpenAsync(hdr: false);
            if (media.FfmpegSource is { } ffmpeg)
            {
                // The MSS exists once CreateMediaPlaybackItem installed its handlers (the mount did that).
                var mss = ffmpeg.GetMediaStreamSource();
                var pointer = ((WinRT.IWinRTObject)mss).NativeObject.ThisPtr;
                var body = await RunEngineAsync(() => host.RunSource(pointer, seconds, frameRate, present));
                if (body.Contains("MF_MEDIASOURCE_SERVICE): fails", StringComparison.Ordinal) || body.Contains("at QI IMFGetService", StringComparison.Ordinal))
                {
                    // MediaPlayer consumes the WinRT MediaSource wrapper; its IMFGetService can expose the IMFMediaSource.
                    using var wrapper = Windows.Media.Core.MediaSource.CreateFromMediaStreamSource(mss);
                    var wrapperPointer = ((WinRT.IWinRTObject)wrapper).NativeObject.ThisPtr;
                    body = "Attempt 1 (MediaStreamSource) failed; attempt 2 (MediaSource wrapper)\n"
                        + await RunEngineAsync(() => host.RunSource(wrapperPointer, seconds, frameRate, present));
                    GC.KeepAlive(wrapper);
                }
                GC.KeepAlive(mss);
                report += body;
            }
            else if (media.RandomStream is { } random)
            {
                var pointer = WinRT.MarshalInterface<IRandomAccessStream>.FromManaged(random);
                owned.Add(pointer);
                report += await RunEngineAsync(() => host.RunStream(pointer, mime, seconds, frameRate, present));
            }
            else report += "Route not covered by the probe\n";
        }
        catch (Exception ex) { report += $"Present error: {ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8}\n"; }
        finally
        {
            if (present) report += await host.CloseAsync();
            foreach (var pointer in owned) Marshal.Release(pointer);
        }
        DebugPresentEngineSwitch.Report(report);
        // Step names, HRESULTs and counts only: the report never holds the URL.
        foreach (var line in report.Split('\n', StringSplitOptions.RemoveEmptyEntries)) Log.Info("present-engine: " + line);
        // Leave once this mount (and the start lifecycle holding it) has returned.
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, Leave);
    }

    // ---- Interactive engine player (present-engine player) ----

    private DebugEnginePresent? _enginePlayer;
    private DispatcherTimer? _engineTimer;
    private string _engineRoute = string.Empty;
    private bool _engineStatsVisible = true;
    private (long Ticks, ulong Rendered, ulong Dropped) _engineSample;
    private (ulong Rendered, ulong Dropped) _engineLastSecond;
    // Tap merging and hold scan (as the normal player): presses move a target, one seek follows.
    private readonly PlaybackHoldScan _engineHold = new();
    private VirtualKey? _engineHoldKey;
    private double? _engineTapTarget;
    private long _engineTapAt;
    private string _engineLastSeek = "none";
    private int _engineTicks;
    // The engine restarts its counters on seek and pause; keep running totals across those.
    private (ulong Rendered, ulong Dropped, ulong Corrupted) _engineBase, _engineRaw;
    // Premature ends reanchored at one source position; a repeat there leaves instead of looping.
    private double _engineLastReconnect = double.NaN;
    // Reconnects in a row with no frames shown in between; capped so a bad mount cannot loop.
    private int _engineReconnects;
    private ulong _engineRenderedAtMount;
    private bool _engineReanchoring;

    internal bool EnginePlayerActive => _enginePlayer is { HasSession: true };

    /// <summary>Plays this mount's routed source in an engine session until Back, end or error.</summary>
    private async Task StartEnginePlayerAsync(Mount media, string mime)
    {
        media.VideoOutputGuard?.Dispose();
        media.VideoOutputGuard = null;
        _engineRoute = RouteText(media);
        // FFmpegInteropX FastSeek needs a MediaPlayer session; the engine player has none, so the mount sets
        // wrapper bale.30's bale_fast_seek_without_session (keyframe landings). Verified on 4K software AV1.
        if (media.FfmpegSource is not null && media.Route.SoftwareVideo
            && string.Equals(media.Route.VideoCodec, "av1", StringComparison.OrdinalIgnoreCase))
            _engineRoute += " · AV1 software, sessionless fast seek";
        var host = new DebugEnginePresent();
        var report = $"Engine player (route {_engineRoute}; {mime}; start {media.StartPosition:0.###}s)\n";
        try
        {
            report += await host.OpenAsync(hdr: false);
            // A forward-only mount (progressive remux, HLS through FFmpeg) already opens where it plays,
            // on a clock that starts at 0 there; only seekable sources take the start position
            // (as OnMediaOpened does for MediaPlayer).
            var start = media.OpensAtStart ? 0 : media.StartPosition;
            var paused = media.StartPaused;
            if (media.FfmpegSource is { } ffmpeg)
            {
                var mss = ffmpeg.GetMediaStreamSource();
                if (media.Progressive is not null && _duration is > 0 and var title)
                {
                    // The engine ends at the duration it reads at load: give it the rest of the title from
                    // this mount's origin instead of FFmpeg's estimate of what it has probed.
                    var origin = media.Transport.Timeline.SourceForPlayer(0) ?? 0;
                    var remaining = Math.Max(1, title - origin);
                    mss.Duration = TimeSpan.FromSeconds(remaining);
                    report += string.Create(CultureInfo.InvariantCulture,
                        $"Forward-only mount: origin {origin:0.###}s, duration set to {remaining:0.###}s\n");
                }
                var pointer = ((WinRT.IWinRTObject)mss).NativeObject.ThisPtr;
                report += await RunEngineAsync(() => host.OpenSession(pointer, null, start, paused));
                if (!host.HasSession && report.Contains("MF_MEDIASOURCE_SERVICE): fails", StringComparison.Ordinal))
                {
                    var wrapper = Windows.Media.Core.MediaSource.CreateFromMediaStreamSource(mss);
                    var wrapperPointer = ((WinRT.IWinRTObject)wrapper).NativeObject.ThisPtr;
                    report += "Attempt 2 (MediaSource wrapper)\n" + await RunEngineAsync(() => host.OpenSession(wrapperPointer, null, start, paused));
                    media.EngineKeepAlive = wrapper;
                }
            }
            else if (media.RandomStream is { } random)
            {
                var pointer = WinRT.MarshalInterface<IRandomAccessStream>.FromManaged(random);
                try { report += await RunEngineAsync(() => host.OpenSession(pointer, mime, start, paused)); }
                finally { Marshal.Release(pointer); }
            }
            else report += "Route not covered by the engine player\n";
        }
        catch (Exception ex) { report += $"Engine player error: {ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8}\n"; }
        foreach (var line in report.Split('\n', StringSplitOptions.RemoveEmptyEntries)) Log.Info("engine-player: " + line);
        DebugPresentEngineSwitch.Report(report);
        if (!host.HasSession)
        {
            DebugPresentEngineSwitch.Report(report + await host.CloseAsync());
            _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, Leave);
            return;
        }
        _enginePlayer = host;
        // The mount is open from Bale's side: seeks/reanchors wait on Opening, the clock on Started.
        media.Opened = true;
        media.Started = true;
        media.Opening.TrySetResult(true);
        _engineSample = (Environment.TickCount64, 0, 0);
        _engineBase = _engineRaw = default;
        _engineRenderedAtMount = 0;
        _engineTapTarget = null;
        _engineHoldKey = null;
        _engineHold.Release();
        SetLoading(false);
        _engineTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(100) };
        _engineTimer.Tick += (_, _) => OnEngineTick();
        _engineTimer.Start();
        UpdateEnginePlayer();
    }

    /// <summary>100 ms: scan and merged taps; the stats pane every 500 ms (or while scanning/merging).</summary>
    private void OnEngineTick()
    {
        try
        {
            var now = Environment.TickCount64;
            var busy = false;
            if (_engineHold.Held && _enginePlayer is { } host && host.TryState(out var held))
            {
                busy = _engineHold.Tick(now, _engineTapTarget ?? EngineSourcePosition(held), _duration ?? held.Duration) is not null
                    || _engineTapTarget is not null;
            }
            else if (_engineTapTarget is { } target && now - _engineTapAt >= TapMergeMs)
            {
                // Taps merge: once presses stop for a moment, seek once to where they added up.
                _engineTapTarget = null;
                _ = EngineSeekSourceAsync(target, paused: _enginePlayer is { } player && player.TryState(out var tapped) && tapped.Paused);
            }
            else busy = _engineTapTarget is not null;
            if (busy || ++_engineTicks % 5 == 0) UpdateEnginePlayer();
        }
        catch (Exception ex) { LogFailure("engine player tick", ex); }
    }

    private const long TapMergeMs = 400;

    private void UpdateEnginePlayer()
    {
        try
        {
            if (_enginePlayer is not { } host || !host.TryState(out var state)) return;
            if (state.FramesRendered < _engineRaw.Rendered || state.FramesDropped < _engineRaw.Dropped)
                _engineBase = (_engineBase.Rendered + _engineRaw.Rendered, _engineBase.Dropped + _engineRaw.Dropped,
                    _engineBase.Corrupted + _engineRaw.Corrupted);
            _engineRaw = (state.FramesRendered, state.FramesDropped, state.FramesCorrupted);
            state.FramesRendered += _engineBase.Rendered;
            state.FramesDropped += _engineBase.Dropped;
            state.FramesCorrupted += _engineBase.Corrupted;
            var now = Environment.TickCount64;
            if (now - _engineSample.Ticks >= 1000)
            {
                _engineLastSecond = (state.FramesRendered - Math.Min(state.FramesRendered, _engineSample.Rendered),
                    state.FramesDropped - Math.Min(state.FramesDropped, _engineSample.Dropped));
                _engineSample = (now, state.FramesRendered, state.FramesDropped);
            }
            var source = EngineSourcePosition(state);
            if (_attempt is { } current && !_engineReanchoring && !(current.Media is { } mounted && StreamGaveUp(mounted)))
                current.Position = _sourcePosition = source;
            if (_engineReanchoring) return;
            if (state.FramesRendered > _engineRenderedAtMount + 24) _engineReconnects = 0;
            if (state.Ended && !state.Failed && _attempt?.Media is { Progressive: not null }
                && _duration is > 0 and var titleDuration && source < titleDuration - 5
                && !(Math.Abs(source - _engineLastReconnect) < 1) && _engineReconnects < 3)
            {
                _engineReconnects++;
                _engineRenderedAtMount = state.FramesRendered;
                // A forward-only stream ended before the title did (the HLS window or a cut-off
                // progressive response): reconnect there, as the normal player does (protocol §6.2).
                _engineLastReconnect = source;
                Log.Info($"engine-player: stream ended early at source {source:0.###}s of {titleDuration:0.###}s; reconnecting");
                _ = EngineSeekSourceAsync(source, paused: false);
                return;
            }
            if (state.Ended || state.Failed)
            {
                Log.Info($"engine-player: {(state.Failed ? "engine error" : "ended")} at source {source:0.###}s");
                _ = CloseEnginePlayerAsync(leave: true);
                return;
            }
            var status = state.Seeking ? "seeking" : state.Waiting ? "buffering" : state.Paused ? "paused" : "playing";
            var titleLength = _duration is > 0 and var known ? known : state.Duration;
            var hours = titleLength >= 3600;
            var clock = PlaybackTransportFeedback.Clock(source, forceHours: hours);
            var total = double.IsFinite(titleLength) ? PlaybackTransportFeedback.Clock(titleLength, forceHours: hours) : "?";
            host.SetOverlay(!_engineStatsVisible ? null : FormattableString.Invariant(
                $"Engine player · {_engineRoute}\n{clock} / {total} · {status}\nVideo {state.Width}x{state.Height} · {state.FramesPerSecond:0.###} fps\nFrames shown {state.FramesRendered} · dropped {state.FramesDropped} · corrupted {state.FramesCorrupted}\nLast second +{_engineLastSecond.Rendered} shown / +{_engineLastSecond.Dropped} dropped\nJitter {state.Jitter:0.###} · frame delay {state.FrameDelay:0.###}\n{EnginePendingText()}Last seek: {_engineLastSeek}\nA pause · LT/RT -10/+30 s · LB/RB chapters · View stats · B leave"));
        }
        catch (Exception ex) { LogFailure("engine player tick", ex); }
    }

    private string EnginePendingText()
    {
        var hours = _duration >= 3600;
        if (_engineHold.Target is { } scan)
            return (_engineHold.Direction > 0 ? "Fast-forward → " : "Rewind → ") + PlaybackTransportFeedback.Clock(scan, forceHours: hours) + "\n";
        return _engineTapTarget is { } tap ? "Skip → " + PlaybackTransportFeedback.Clock(tap, forceHours: hours) + "\n" : string.Empty;
    }

    /// <summary>The engine's player clock as a title (source) position.</summary>
    private double EngineSourcePosition(in EngineSessionState state) =>
        _attempt?.Media?.Transport.Timeline.SourceForPlayer(state.Position) ?? state.Position;

    /// <summary>
    /// Seeks the engine player to a title (source) position. Seekable sources seek the engine in
    /// player time; forward-only ones (progressive remux, HLS through FFmpeg) take the normal player's
    /// path: an HLS remount inside the server's window, else a server reanchor. Both rebuild the mount,
    /// which reopens the engine player at the new origin.
    /// </summary>
    private async Task<bool> EngineSeekSourceAsync(double source, bool paused)
    {
        if (_attempt is not { Media: { } media } attempt || _enginePlayer is not { } host) return false;
        source = Math.Max(0, _duration is > 0 and var total ? Math.Min(source, total) : source);
        if (media.Progressive is null)
        {
            var target = media.Transport.Timeline.PlayerForSource(source) ?? source;
            // Approximate: the engine may land on the keyframe before the target instead of decoding up
            // to it (FastSeek needs a MediaPlayer session in FFmpegInteropX; this asks the engine instead).
            var started = Environment.TickCount64;
            var hr = host.Seek(target, approximate: true);
            if (paused && hr >= 0) hr = host.Pause();
            if (hr < 0)
            {
                _engineLastSeek = $"failed hr=0x{unchecked((uint)hr):X8}";
                return false;
            }
            // Where did it land? Poll until the engine finishes seeking, then compare with the target.
            var landed = await Task.Run(async () =>
            {
                for (var i = 0; i < 250; i++)
                {
                    await Task.Delay(20);
                    if (!host.TryState(out var after)) return (double?)null;
                    if (!after.Seeking && i > 0) return after.Position;
                }
                return null;
            });
            var elapsed = Environment.TickCount64 - started;
            _engineLastSeek = landed is { } at
                ? string.Create(CultureInfo.InvariantCulture,
                    $"target {target:0.###}s → landed {at:0.###}s ({(target - at > 0.25 ? "keyframe, fast" : "exact")}, {elapsed} ms)")
                : "no landing seen within 5 s";
            Log.Info($"engine-player: seek approximate source={source:0.###} player={target:0.###} {_engineLastSeek}");
            return true;
        }
        if (_engineReanchoring || !_lifecycle.Wait(0))
        {
            Log.Info("engine-player: seek busy");
            return false;
        }
        _engineReanchoring = true;
        try
        {
            var request = new PlaybackSeek(source, paused);
            Mount? replacement;
            if (media.Transport.IsHls && request.CanSeekInMount(attempt.Plan!, isHls: true, canSeek: true))
            {
                Log.Info($"engine-player: seek source={source:0.###} action=remount");
                replacement = await RemountHlsAsync(attempt, request, paused);
            }
            else if (attempt.ServerFeatures.Contains(PlaybackSeekReanchor.Feature))
            {
                Log.Info($"engine-player: seek source={source:0.###} action=reanchor");
                replacement = await ReanchorSeekAsync(attempt, media, source, paused);
            }
            else
            {
                Log.Info("engine-player: seek unavailable (forward-only, no reanchor feature)");
                return false;
            }
            Log.Info($"engine-player: seek {(replacement is null ? "failed" : "remounted")}");
            _engineLastSeek = replacement is null ? "reanchor failed"
                : string.Create(CultureInfo.InvariantCulture, $"target {source:0.###}s → reanchored at {replacement.Transport.Timeline.SourceForPlayer(0) ?? source:0.###}s (server keyframe)");
            return replacement is not null;
        }
        catch (Exception ex)
        {
            LogFailure("engine player seek", ex);
            return false;
        }
        finally
        {
            _engineReanchoring = false;
            _lifecycle.Release();
        }
    }

    /// <summary>Keys while the engine player is up (Bale's map); true when handled.</summary>
    private bool HandleEngineKey(VirtualKey key, bool keyDown, bool firstDown)
    {
        if (_enginePlayer is not { HasSession: true } host) return false;
        if (key is VirtualKey.GamepadView or VirtualKey.I)
        {
            if (keyDown && firstDown)
            {
                _engineStatsVisible = !_engineStatsVisible;
                UpdateEnginePlayer();
            }
            return true;
        }
        if (key is VirtualKey.GamepadB or VirtualKey.Escape or VirtualKey.GoBack)
        {
            if (keyDown && firstDown) _ = CloseEnginePlayerAsync(leave: true);
            return true;
        }
        // Releasing a held trigger commits the scan's target (one seek); a short tap's target merges.
        if (!keyDown && _engineHoldKey == key)
        {
            _engineHoldKey = null;
            var forward = _engineHold.Direction > 0;
            if (_engineHold.Release() is { } scanned)
            {
                _engineTapTarget = null;
                Log.Info($"engine-player: scan release target={scanned:0.###}");
                _ = EngineSeekSourceAsync(scanned, paused: host.TryState(out var released) && released.Paused);
            }
            else if (host.TryState(out var tapped))
            {
                // A tap skips on release; taps in a row merge into one seek.
                _engineTapTarget = PlaybackSeek.SkipTarget(_engineTapTarget ?? EngineSourcePosition(tapped), _duration ?? tapped.Duration, forward);
                _engineTapAt = Environment.TickCount64;
            }
            return true;
        }
        var action = PlaybackRemoteKeys.Action((int)key, keyDown, firstDown, cleanPlayback: true);
        if (action == PlaybackKeyAction.None) return false;
        if (action == PlaybackKeyAction.ConsumeOnly || !host.TryState(out var state)) return true;
        switch (action)
        {
            case PlaybackKeyAction.PlayPause or PlaybackKeyAction.Select:
                Log.Info($"engine-player: {(state.Paused ? "play" : "pause")} hr=0x{unchecked((uint)(state.Paused ? host.Play() : host.Pause())):X8}");
                break;
            case PlaybackKeyAction.SkipBack or PlaybackKeyAction.SkipForward:
                _engineHoldKey = key;
                _engineHold.Press(action == PlaybackKeyAction.SkipForward, Environment.TickCount64);
                break;
            case PlaybackKeyAction.PreviousChapter or PlaybackKeyAction.NextChapter:
                var chapters = EngineChapters();
                Log.Info($"engine-player: chapters={chapters.Count}");
                if (PlaybackChapters.Target(chapters.Select(chapter => chapter.StartSeconds), EngineSourcePosition(state),
                        action == PlaybackKeyAction.NextChapter) is { } chapter)
                    _ = EngineSeekSourceAsync(chapter, state.Paused);
                break;
            case PlaybackKeyAction.Stop:
                _ = CloseEnginePlayerAsync(leave: true);
                break;
            case PlaybackKeyAction.OpenOptions:
                _engineStatsVisible = !_engineStatsVisible;
                break;
        }
        UpdateEnginePlayer();
        return true;
    }

    private List<PlayedChapter> EngineChapters() => (_attempt?.PlayingFile?.Chapters ?? [])
        .Where(chapter => chapter.StartSeconds is { } start && double.IsFinite(start) && start >= 0)
        .OrderBy(chapter => chapter.StartSeconds).ToList();

    /// <summary>Debug server play/pause/toggle for the engine player.</summary>
    internal Task<(string Status, string Body)> EnginePlaybackAsync(DebugPlaybackControl request)
    {
        if (_enginePlayer is not { HasSession: true } host || !host.TryState(out var state))
            return Task.FromResult(("409 Conflict", "no engine player\n"));
        var pause = request == DebugPlaybackControl.Pause || request == DebugPlaybackControl.Toggle && !state.Paused;
        var hr = pause ? host.Pause() : host.Play();
        UpdateEnginePlayer();
        return Task.FromResult(hr >= 0
            ? ("200 OK", string.Create(CultureInfo.InvariantCulture, $"Engine player: {(pause ? "paused" : "playing")} at {state.Position:0.###}s\n"))
            : ("500 Internal Server Error", $"engine hr=0x{unchecked((uint)hr):X8}\n"));
    }

    /// <summary>Debug server seek for the engine player (engine time).</summary>
    internal async Task<(string Status, string Body)> EngineSeekAsync(double seconds, bool pause)
    {
        if (_enginePlayer is not { HasSession: true }) return ("409 Conflict", "no engine player\n");
        var ok = await EngineSeekSourceAsync(seconds, pause);
        UpdateEnginePlayer();
        return ok
            ? ("200 OK", string.Create(CultureInfo.InvariantCulture, $"Engine player: seek source {seconds:0.###}s{(pause ? " paused" : string.Empty)}\n"))
            : ("409 Conflict", "engine player seek failed or busy\n");
    }

    /// <summary>Stops the engine player (UI thread); <paramref name="leave"/> also leaves the player.</summary>
    private async Task CloseEnginePlayerAsync(bool leave)
    {
        if (_enginePlayer is not { } host) return;
        // Clear at once: a reanchor's new mount may open the next engine player while this one closes.
        _enginePlayer = null;
        _engineTimer?.Stop();
        _engineTimer = null;
        string closing;
        try { closing = await host.CloseAsync(); }
        catch (Exception ex) { closing = $"close error {ex.GetType().Name}\n"; }
        foreach (var line in closing.Split('\n', StringSplitOptions.RemoveEmptyEntries)) Log.Info("engine-player: " + line);
        DebugPresentEngineSwitch.Report(DebugPresentEngineSwitch.LastReport + closing);
        if (leave) Leave();
    }

    private static Task<string> RunEngineAsync(Func<string> run) =>
        Task.Factory.StartNew(run, CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default);
}
#endif
