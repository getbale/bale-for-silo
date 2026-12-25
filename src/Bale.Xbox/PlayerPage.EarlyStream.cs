using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// The film is asked for as soon as its plan is there, while the player may still fade in: its first bytes, its index and what lies
/// at its place (native/bale-core/src/resume_ahead.rs) are then there when the demuxer asks. Only an original opens
/// early. A remux or an HLS package is one stream from the place on, which its mount opens.
/// </summary>
public sealed partial class PlayerPage
{
    /// <param name="Transport">Whose login and headers the stream uses: the mount that takes the stream takes it too.</param>
    private sealed record EarlyStream(PlaybackPlan Plan, double PlayerStart, PlaybackMedia Transport, Task<RustRangeStream> Opening);

    /// <summary>Opens the stream of the attempt's plan for a mount at <paramref name="playerStart"/>.</summary>
    private static void OpenStreamEarly(Attempt attempt, double playerStart)
    {
        var transport = attempt.Client.Playback.OpenMedia(attempt.Plan!);
        if (transport.IsHls || transport.IsProgressive) return;
        attempt.EarlyStream = new(attempt.Plan!, playerStart, transport,
            transport.OpenNativeStreamAsync(attempt.Cancellation.Token, OlderReader(attempt), StartWindow(attempt, playerStart).To));
    }

    /// <summary>The attempt's early stream if this mount is the one it was opened for. Any other mount closes it.</summary>
    private static EarlyStream? EarlyStreamFor(Attempt attempt, double playerStart)
    {
        if (attempt.EarlyStream is { } early && !(ReferenceEquals(early.Plan, attempt.Plan) && early.PlayerStart == playerStart))
            DropEarlyStream(attempt);
        return attempt.EarlyStream;
    }

    private static void DropEarlyStream(Attempt attempt)
    {
        if (attempt.EarlyStream is not { } early) return;
        attempt.EarlyStream = null;
        Abandon(early.Opening);
    }

    /// <summary>Where a mount at <paramref name="playerStart"/> opens. Only the attempt's resume may do so beside its place.</summary>
    private static PlaybackStartWindow StartWindow(Attempt attempt, double playerStart)
    {
        var resume = attempt.ResumesAt == playerStart;
#if DEBUG_SERVER
        resume = attempt.FfmpegTuning.OpenAt switch { DebugOpenAt.Window => true, DebugOpenAt.Exact => false, _ => resume };
#endif
        return resume ? PlaybackStartWindow.Resume(playerStart) : PlaybackStartWindow.Exact(playerStart);
    }

    /// <summary>
    /// Null: the engine's reader (native/bale-core/src/film_reader.rs) reads the film. In debug builds
    /// <c>bale-debug.sh ffmpeg-tune prefetch=N</c> gives it to Bale's older one, to compare the two.
    /// </summary>
    private static int? OlderReader(Attempt attempt)
    {
#if DEBUG_SERVER
        return attempt.FfmpegTuning.Prefetch;
#else
        return null;
#endif
    }
}
