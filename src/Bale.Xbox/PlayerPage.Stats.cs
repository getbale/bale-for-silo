#if DEBUG_SERVER
using System.Diagnostics;
using System.Globalization;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Media.Playback;
using Windows.System;

namespace Bale.Xbox;

public sealed partial class PlayerPage
{
    private IReadOnlyList<(string Label, string Value)> _statsRows = [];
    private IReadOnlyList<(string Label, string Value)> _renderedStatsRows = [];

    internal string DebugRustStatsPane => _face is not { } face ? string.Empty
        : RustSurface.DebugLine("stats_pane", face.DebugPane.IsDrawn, face.DebugPane.Text);

    internal IReadOnlyList<(string Label, string Value)> DebugStatsRows
    {
        get
        {
            // stats and where must see the post-start engine, even between timer ticks.
            if (_attempt is { } attempt) RefreshStats(attempt);
            return _statsRows;
        }
    }
    internal bool DebugStatsVisible { get; private set; }
    internal string DebugHdrOutput => DebugHdrPlayback.Output(_attempt?.PretendHdr == true, _attempt?.Plan,
        _attempt is { Media: { } media } attempt && attempt.FfmpegTuning.RequiresToneMapGuard(media.Route));
    internal string DebugLateFrameTrace => _attempt?.Media?.FrameDelivery?.DescribeLateFrameTrace()
        ?? "frame trace unavailable (no software video observer)\n";

    internal void ResetDebugLateFrameTrace() => _attempt?.Media?.FrameDelivery?.ResetLateFrameTrace();

    internal void ToggleDebugStats()
    {
        try
        {
            DebugStatsVisible = _face?.DebugTogglePane() == true;
            _renderedStatsRows = [];
            if (DebugStatsVisible) RenderStatsRows();
        }
        catch (Exception ex) { LogFailure("stats toggle", ex); }
    }

    internal void RefreshDebugStatsRows()
    {
        if (DebugStatsVisible) RenderStatsRows();
    }

    private void ResetStats(Attempt? attempt = null)
    {
        try { SetStats(PlanStats(attempt)); }
        catch (Exception ex) { LogFailure("stats reset", ex); }
    }

    private void RefreshStats(Attempt attempt)
    {
        try
        {
            // The official rows (and the throughput sample) come from the Stats tab's reader.
            var stats = RefreshHudStats(attempt);
            string? processCpu = null;
            PlaybackFrameDeliverySnapshot? frames = null;
            if (attempt.Media is { } media)
            {
                processCpu = ReadProcessCpu(media);
                frames = media.FrameDelivery?.Read();
                if (media.HasSource) media.VideoMediaType?.Refresh(media.Figures!, media.Started);
                var bufferingTicks = media.BufferingTicks;
                if (media.BufferingSince is { } started) bufferingTicks += Math.Max(0, Stopwatch.GetTimestamp() - started);
                stats = stats with
                {
                    BufferingCount = media.BufferingCount,
                    BufferingSeconds = bufferingTicks / (double)Stopwatch.Frequency,
                };
            }
            SetStats(stats, processCpu, frames);
        }
        catch (Exception ex) { LogFailure("stats refresh", ex); }
    }

    private static string ReadProcessCpu(Mount media)
    {
        var now = Stopwatch.GetTimestamp();
        var value = DebugProcessCpu.Read(out var failure);
        if (failure is not null && failure != media.LastCpuFailure) Log.Info("player: " + failure);
        media.LastCpuFailure = failure;
        var wall = media.CpuTimestamp is { } previous ? Stopwatch.GetElapsedTime(previous, now) : TimeSpan.Zero;
        var usage = DebugFfmpegPlaytest.CpuUsage(media.CpuTime, value, wall, Environment.ProcessorCount);
        media.CpuTime = value;
        media.CpuTimestamp = now;
        return failure is null ? usage : string.Create(CultureInfo.InvariantCulture, $"{failure} · {Environment.ProcessorCount} CPUs");
    }

    private static void ReadTrackVideoMediaType(Mount media)
    {
        media.VideoMediaType = new(media.Route.UseFfmpeg ? "ffmpeg" : media.Transport.IsHls ? "hls" : "native");
        media.VideoMediaType.Opened(media.Film.Figures());
    }

    /// <summary>The news carries the event's own time, so a busy UI does not inflate the buffering duration.</summary>
    private static void RecordBuffering(Mount media, FilmNews news)
    {
        var now = (long)(news.Value * Stopwatch.Frequency);
        if (news.Kind == FilmNewsKind.WaitBegan && media.BufferingSince is null)
        {
            media.BufferingCount++;
            media.BufferingSince = now;
        }
        else if (news.Kind == FilmNewsKind.WaitEnded && media.BufferingSince is { } started)
        {
            media.BufferingTicks += Math.Max(0, now - started);
            media.BufferingSince = null;
        }
    }

    /// <summary>frame-log: the film has an observer of its frames, which the mount owns from here on.</summary>
    private static void ObserveFrames(Mount media, nint observer)
    {
        var film = media.Film;
        try
        {
            media.FrameDelivery = new(observer, () => TimeSpan.FromSeconds(film.Now().Position),
                () => film.Reads().File is { } file ? (file.DemandWaits, file.DemandWaitTime) : null);
        }
        catch (Exception ex) { LogFailure("frame delivery observer", ex); }
    }

    /// <summary>
    /// The AV1 decoder (and the debug switch): which decoder this mount's open actually used, from the engine FFmpegInteropX
    /// reports (rav1g's provider reports D3D11), the output check's mark verdict, the fork's "Bale rav1g:" lines and, when rav1g.dll
    /// is not usable, why (Rav1gLibrary).
    /// </summary>
    private static string Av1DecoderRow(Attempt? attempt, Mount? media)
    {
        if (attempt is null || media?.HasSource != true) return "unavailable";
        if (!media.SoftwareVideo || media.Route.VideoCodec != "av1") return $"not software AV1 · switch {attempt.Av1Decoder}";
        var (_, _, fallback, failed, output) = media.Rav1gRoute ? DebugRav1gLog.Snapshot() : default;
        return Rav1gPolicy.Describe(attempt.Av1Decoder, media.Rav1gRoute, Rav1gLibrary.Usable ? null : Rav1gLibrary.Detail,
            media.Figures!.GpuEngine ?? (media.Rav1gRoute ? media.Rav1gActive : null), media.Figures.Verdict,
            fallback, failed, output, attempt.Rav1gRemounted);
    }

    /// <summary>IMFMediaEngine's own frame statistics (its counters restart after a seek or pause).</summary>
    private static string EngineFrames(FilmMoment state) => string.Create(CultureInfo.InvariantCulture,
        $"rendered {state.FramesRendered} · dropped {state.FramesDropped} · corrupted {state.FramesCorrupted} · {(double.IsFinite(state.FramesPerSecond) ? state.FramesPerSecond.ToString("0.00", CultureInfo.InvariantCulture) : "?")} fps · frame delay {(double.IsFinite(state.FrameDelay) ? state.FrameDelay.ToString("0.###", CultureInfo.InvariantCulture) : "?")}");

    private void SetStats(PlaybackStats stats, string? processCpu = null, PlaybackFrameDeliverySnapshot? frames = null)
    {
        (string Label, string Value)[] rows = [.. stats.HudRows()];
        var media = _attempt?.Media;
        var smoothness = stats.Smoothness;
        string? stageLog = null;
        var stageGpu = media?.StageGpuTiming.ReadRow(out stageLog) ?? "unavailable";
        if (stageLog is not null) Log.Info(stageLog);
        string? peakLog = null;
        var toneMapPeak = media?.ToneMapPeak.ReadRow(out peakLog) ?? "unavailable";
        if (peakLog is not null) Log.Info(peakLog);
        var film = media?.Film.Reads().File;
        var figures = media?.HasSource == true ? media.Figures : null;
        // What FFmpegInteropX was set to, once it was.
        var tuning = figures?.ReadAhead is null ? null : _attempt?.FfmpegTuning;
        var decoder = figures is not null ? DebugDecoderLog.Snapshot() : default;
        rows = [.. rows, ("Player", media?.Player?.Name ?? "unavailable"),
            ("Engine frames", media?.Player is not null ? EngineFrames(media.Film.Now()) : "unavailable"),
            ("Stalls", smoothness?.StallsText ?? "unavailable"),
            ("Dropped (engine)", media?.Player is not null && smoothness is { } measured
                ? measured.DroppedFrames.ToString(CultureInfo.InvariantCulture) : "unavailable"),
            ("Decode rate", decoder.DecodeRateText(stats.FrameRate)),
            ("Stage GPU", stageGpu),
            ("Tone-map peak", toneMapPeak),
            ("Decoder discarded", decoder.DiscardedText),
            ("Starved", decoder.StarvedText),
            ("Playback time", smoothness?.PlaybackTimeText ?? "unavailable"),
            ("HDR output", DebugHdrOutput),
            ("Display mode", DisplayHdrOutput.CurrentModeText()),
            ("Late frames", frames is null ? "unavailable" : string.Create(CultureInfo.InvariantCulture,
                $"{frames.LateFrames} · {frames.RecentLateFrames}/10s ({frames.RecentLateFramesPerSecond:0.0}/s)")),
            ("Stream waits", film is { GivesParts: true } stream ? string.Create(CultureInfo.InvariantCulture,
                $"{stream.DemandWaits} · max {stream.MaxDemandWaitTime.TotalMilliseconds:0.0} ms · total {stream.DemandWaitTime.TotalMilliseconds:0.0} ms · blocks {stream.BlockFetches} new {stream.BlockAllocations} reused {stream.BlockReuses}") : "unavailable"),
            ("Film reader", film is not null ? string.Create(CultureInfo.InvariantCulture,
                $"{film.BufferedBytes >> 20} MiB ahead · HTTP/3 {film.Http3Bytes >> 20} of {film.DownloadedBytes >> 20} MiB · retries {film.Retries} · reconnects {film.Reconnects}") : "unavailable"),
            ("Read-ahead", figures?.ReadAhead ?? "unavailable"),
            ("Stream reads", figures?.StreamReads ?? "unavailable"),
            ("FFmpeg HDR", figures?.HdrSupport ?? "unavailable"),
            ("FFmpeg decoder override", tuning?.DecoderOverride ?? "unavailable"),
            ("FFmpeg tone map override", tuning?.ToneMapOverride ?? "unavailable"),
            ("FFmpeg colour info override", tuning?.ColorInfoOverride ?? "unavailable"),
            ("AV1 decoder", Av1DecoderRow(_attempt, media)),
            ("Video media type (track)", media?.VideoMediaType?.Track ?? "unavailable"),
            ("Video media type (mss)", media?.VideoMediaType?.Sample ?? "unavailable"),
            ("Xbox memory", DebugXboxMemory.Describe()),
            ("Delivered ahead", frames?.DeliveredAheadSeconds is { } ahead
                ? ahead.ToString("0.000", CultureInfo.InvariantCulture) + " s" : "unavailable")];
        // Debug-only process load is a Bale diagnostic, after the official HUD rows.
        if (processCpu is not null) rows = [.. rows, ("CPU", processCpu)];
        if (_statsRows.SequenceEqual(rows)) return;
        _statsRows = rows;
        if (DebugStatsVisible) RenderStatsRows();
    }

    /// <summary>Right stick (keyboard U/N) scrolls the stats pane while it's open; true when handled.</summary>
    internal bool ScrollDebugStats(VirtualKey key)
    {
        if (!DebugStatsVisible) return false;
        double? step = key switch
        {
            VirtualKey.GamepadRightThumbstickUp or VirtualKey.U => -60,
            VirtualKey.GamepadRightThumbstickDown or VirtualKey.N => 60,
            _ => null,
        };
        if (step is not { } delta) return false;
        _face?.DebugScrollPane(delta);
        return true;
    }

    private void RenderStatsRows()
    {
        var rows = _statsRows.Where(row => !DebugServer.StatsRowFilter.IsHidden(row.Label)).ToArray();
        if (_renderedStatsRows.SequenceEqual(rows)) return;
        _renderedStatsRows = rows;
        _face?.DebugFillPane(rows);
    }

    /// <summary>For <c>bale-debug.sh where</c>.</summary>
    internal string DebugSkipMarkers => _face?.DebugSkipMarkers ?? "none";

    internal void DebugShowVersionNotice() => _face?.DebugShowVersionNotice();

    internal void DebugShowBufferingNotice() => _face?.DebugShowQualityNotice();

    internal void ResetPlayerLayer() => _face?.DebugResetLayer();
}
#endif
