namespace Bale.Core.Playback;

/// <summary>
/// A playing engine whose clock stands still is waiting for data. IMFMediaEngine keeps reporting Playing, with no waiting
/// event, when a media source's sample requests go unanswered (measured 2026-12-10: 90 s through an outage).
/// </summary>
public sealed class FrozenClock
{
    /// <summary>Longer than any hitch of a running clock; the engine's clock is polled every 100 ms.</summary>
    public const long LimitMs = 1_000;
    /// <summary>Closer to the end than this, a clock that stopped is the end arriving.</summary>
    private const double EndSeconds = 1;

    private double _position = double.NaN;
    private long _since;

    /// <param name="running">The engine says it plays: not paused, seeking, waiting, ended or failed.</param>
    /// <returns>True while the clock has stood still for <see cref="LimitMs"/>.</returns>
    public bool Observe(double position, double duration, bool running, long nowMs)
    {
        if (!running || position != _position)
        {
            _position = position;
            _since = nowMs;
            return false;
        }
        return nowMs - _since >= LimitMs && !(duration - position < EndSeconds);
    }
}
