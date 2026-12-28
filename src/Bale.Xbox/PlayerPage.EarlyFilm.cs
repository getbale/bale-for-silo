using Bale.Core.Native;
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
    /// <summary>A film whose reader opens before its mount, which takes it over.</summary>
    /// <param name="Leaving">Ends the opening with the attempt, until the mount does so itself.</param>
    private sealed record EarlyFilm(PlaybackPlan Plan, double PlayerStart, PlaybackMedia Transport, FilmPlayer Backend,
        CancellationTokenRegistration Leaving);

    /// <summary>Opens the reader of the attempt's plan for a mount at <paramref name="playerStart"/>.</summary>
    private void OpenFilmEarly(Attempt attempt, double playerStart)
    {
        var transport = attempt.Client.Playback.OpenMedia(attempt.Plan!);
        if (transport.IsHls || transport.IsProgressive) return;
        var backend = NewFilm();
        attempt.EarlyFilm = new(attempt.Plan!, playerStart, transport, backend, attempt.Cancellation.Token.Register(backend.Film.Interrupt));
        backend.Film.Read(attempt.Play!, FilmStartAt(attempt, playerStart));
    }

    /// <summary>The attempt's early film if this mount is the one it was opened for. Any other mount closes it.</summary>
    private static EarlyFilm? TakeEarlyFilm(Attempt attempt, double playerStart)
    {
        if (attempt.EarlyFilm is not { } early) return null;
        if (!ReferenceEquals(early.Plan, attempt.Plan) || early.PlayerStart != playerStart)
        {
            DropEarlyFilm(attempt);
            return null;
        }
        attempt.EarlyFilm = null;
        early.Leaving.Dispose();
        return early;
    }

    private static void DropEarlyFilm(Attempt attempt)
    {
        if (attempt.EarlyFilm is not { } early) return;
        attempt.EarlyFilm = null;
        early.Leaving.Dispose();
        Cleanup("close early film", () => early.Backend.Film.Close());
    }

    /// <summary>Where the reader of a mount at <paramref name="playerStart"/> begins, and how much of the film it needs there.</summary>
    private static FilmStart FilmStartAt(Attempt attempt, double playerStart) =>
        new(playerStart, StartWindow(attempt, playerStart).To) { OlderReader = OlderReader(attempt) };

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
