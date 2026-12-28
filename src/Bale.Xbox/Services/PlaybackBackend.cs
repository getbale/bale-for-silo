using System.Diagnostics;
using Bale.Core.Playback;
using Windows.Media.Playback;

namespace Bale.Xbox.Services;

/// <summary>
/// What the page's transport, seeks, subtitle clock and Up Next need of a player: the app's is a film (<see cref="FilmPlayer"/>),
/// the Linux tests compile this with one they pretend.
/// </summary>
internal abstract class PlaybackBackend
{
    internal PlaybackSmoothnessMeter Smoothness { get; set; } = new();

    internal static double ClockSeconds => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

    internal PlaybackSmoothnessSnapshot ReadSmoothness(double? framesPerSecond) => Smoothness.Read(ClockSeconds, framesPerSecond);

    public abstract PlaybackBackendSession PlaybackSession { get; }

    /// <summary>A short name for logs and stats ("IMFMediaEngine").</summary>
    public abstract string Name { get; }

    public abstract void Play();

    public abstract void Pause();
}

/// <summary>The clock and state of a <see cref="PlaybackBackend"/>, shaped like MediaPlaybackSession.</summary>
internal abstract class PlaybackBackendSession
{
    /// <summary>The player position; setting it seeks, and <see cref="SeekCompleted"/> or <see cref="SeekRefused"/> follows.</summary>
    public abstract TimeSpan Position { get; set; }

    public abstract MediaPlaybackState PlaybackState { get; }

    public abstract bool CanSeek { get; }

    public abstract double PlaybackRate { get; }

    public abstract uint NaturalVideoWidth { get; }

    public abstract uint NaturalVideoHeight { get; }

    /// <summary>Seekable player-time ranges in seconds.</summary>
    public abstract IReadOnlyList<(double Start, double End)> SeekableRanges();

    public event Action<PlaybackBackendSession, object?>? PlaybackStateChanged;
    public event Action<PlaybackBackendSession, object?>? SeekCompleted;
    /// <summary>The player doesn't go there, and stays where it is.</summary>
    public event Action<PlaybackBackendSession, Exception>? SeekRefused;

    /// <summary>How many handlers watch the state (tests check that every waiter unsubscribes).</summary>
    internal int StateSubscriberCount => PlaybackStateChanged?.GetInvocationList().Length ?? 0;

    protected void RaiseStateChanged() => PlaybackStateChanged?.Invoke(this, null);
    protected void RaiseSeekCompleted() => SeekCompleted?.Invoke(this, null);
    protected void RaiseSeekRefused(Exception why) => SeekRefused?.Invoke(this, why);
}
