using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Media.Playback;

namespace Bale.Xbox;

/// <summary>
/// The Stats tab's readout (Apple's tvOS panel, PlaybackStats.swift) for the Options panel, in every build. The debug
/// overlay (PlayerPage.Stats.cs) adds Bale's diagnostics on top of the same snapshot.
/// </summary>
public sealed partial class PlayerPage
{
    private PlaybackStats _hudStats = new();

    private static PlaybackStats PlanStats(Attempt? attempt, bool? isHls = null)
    {
        // The title's files name a version swap in the Diagnostics rows.
        var stats = attempt is { Plan: { } plan } ? PlaybackStats.FromPlan(plan, isHls, attempt.Request.Detail.Files) : new PlaybackStats();
        // Name the backend once the mount has its route (Bale's engine for the FFmpeg route, from the start, not after the
        // first refresh). Before that nothing is decided: guessing Windows MediaPlayer, or the plan's Native Direct/HLS,
        // showed the wrong engine for a moment as every video started.
        if (attempt?.Media?.Route is not { } route) return stats with { BackendDisplayName = null, BackendRoute = null };
        // Bale's engine names its own route (ReadFilmStats) once its source exists; the plan's guess is MediaPlayer's.
        return route.UseFfmpeg
            ? stats with { BackendDisplayName = "Bale Engine", BackendRoute = null }
            : stats with { BackendDisplayName = "Windows MediaPlayer" };
    }

    /// <summary>
    /// Reads the plan and the opened mount into <see cref="_hudStats"/>. The throughput meter wants one sample a
    /// second, so only the once-a-second refresh samples it; other refreshes keep the last estimate.
    /// </summary>
    private PlaybackStats RefreshHudStats(Attempt attempt, bool sampleBandwidth = true)
    {
        var stats = PlanStats(attempt, attempt.Media?.Transport.IsHls);
        var bandwidth = sampleBandwidth ? null : _hudStats.EstimatedBandwidthBps;
        if (attempt.Media is { } media)
        {
            media.Figures = media.Film.Figures();
            if (media.HasSource) stats = ReadFilmStats(stats, media, media.Figures!);
            if (sampleBandwidth)
            {
                try
                {
                    var (file, forward) = media.Film.Reads();
                    if (file is not null) bandwidth = media.Throughput.Sample(file.DownloadedBytes, file.DownloadTime);
                    else if (forward is not null) bandwidth = media.Throughput.Sample(forward.DownloadedBytes, forward.DownloadTime);
                }
                catch (Exception ex) { LogFailure("stats bandwidth", ex); }
            }
            stats = stats with
            {
                Phase = PhaseOf(media),
                PlaybackRate = media.Player?.PlaybackSession.PlaybackRate,
                Subtitles = _face?.SubtitlesName,
            };
            if (media.Player is { } player)
            {
                var smoothness = player.ReadSmoothness(stats.FrameRate);
                // The engine's own drop count.
                stats = stats with { Smoothness = smoothness, DroppedFrames = (long)smoothness.DroppedFrames };
            }
        }
        // Smoothness keeps renderer drops and waiting-time equivalents separate; audio underruns stay unknown.
        return _hudStats = stats with { EstimatedBandwidthBps = bandwidth };
    }

    /// <summary>The Stats tab's Playback status: a seek in progress, else the backend session's state (none while it is not open).</summary>
    private PlaybackStatsPhase? PhaseOf(Mount media)
    {
        if (_seeking) return PlaybackStatsPhase.Seeking;
        return media.Player?.PlaybackSession.PlaybackState switch
        {
            MediaPlaybackState.Opening => PlaybackStatsPhase.Loading,
            MediaPlaybackState.Buffering => PlaybackStatsPhase.Rebuffering,
            MediaPlaybackState.Playing => PlaybackStatsPhase.Playing,
            MediaPlaybackState.Paused => PlaybackStatsPhase.Paused,
            _ => null,
        };
    }

    /// <summary>
    /// The FFmpeg rows, as the film's own thread read them last (native/bale-native/src/film/figures.rs): the wrapper's streams
    /// take its source lock, which its sample thread may hold while it waits on a decoder.
    /// </summary>
    private static PlaybackStats ReadFilmStats(PlaybackStats stats, Mount media, FilmFigures figures)
    {
        stats = stats with
        {
            BackendDisplayName = "Bale Engine",
            BackendRoute = !media.IsForwardOnly ? "Bale Direct" : media.Transport.IsHls ? "Bale HLS" : "Bale Progressive",
        };
        // Only a debug switch has a library hand over the packets (PlayerPage.PacketSource.cs).
        if (figures.Packets is { } packets) stats = stats with { BackendRoute = $"Bale HLS packets ({packets})" };
        if (figures.Video is { } video)
            stats = stats with
            {
                VideoCodec = PlaybackStats.CompactValue(video.Codec, 80),
                VideoDecoderName = video.Decoder,
                Resolution = video.Width > 0 && video.Height > 0 ? PlaybackStats.Dimensions(video.Width, video.Height) : null,
                FrameRate = video.FramesPerSecond > 0 && double.IsFinite(video.FramesPerSecond)
                    ? video.FramesPerSecond : stats.FrameRate,
            };
        if (figures.Audio is { } audio)
            stats = stats with
            {
                AudioCodec = PlaybackStats.CompactValue(audio.Codec, 80),
                AudioDecoderName = audio.Decoder,
                AudioChannelCount = audio.Channels,
            };
        return stats;
    }
}
