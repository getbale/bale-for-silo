using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>What the player calls a title.</summary>
public static class PlaybackControlsText
{
    /// <summary>The episode's own title for an episode, the title otherwise.</summary>
    public static string Title(ItemDetail detail) =>
        detail.Type == "episode" && !string.IsNullOrWhiteSpace(detail.Subtitle) ? detail.Subtitle.Trim() : detail.Title;
}

/// <summary>
/// A held trigger (owner's map): the press itself does nothing. Released before <see cref="DelayMs"/>
/// it is a tap, which skips; held past it, a steady scan starts from the current position (no skip
/// first) and moves a preview at <see cref="ContentSecondsPerSecond"/> until the release, which
/// commits it as one seek. No speed ladder.
/// </summary>
public sealed class PlaybackHoldScan
{
    /// <summary>Long enough to tell a tap from a hold, short enough that a hold scans at once.</summary>
    public const long DelayMs = 250;
    public const double ContentSecondsPerSecond = 60;

    private NativeHoldScanState _state;

    public PlaybackHoldScan(long delayMs = DelayMs, double rate = ContentSecondsPerSecond)
    {
        BaleCorePlaybackInput.bale_core_hold_scan_init(ref _state, delayMs, rate);
    }

    /// <summary>The scan's preview; null until the hold has lasted the delay.</summary>
    public double? Target => _state.HasTarget != 0 ? _state.Target : null;

    public bool Held => _state.Direction != 0;

    public int Direction => _state.Direction;

    public void Press(bool forward, long nowMs) =>
        BaleCorePlaybackInput.bale_core_hold_scan_press(ref _state, (byte)(forward ? 1 : 0), nowMs);

    /// <summary>Advance a running scan; <paramref name="origin"/> seeds it when the delay has just passed.</summary>
    public double? Tick(long nowMs, double origin, double? duration) =>
        BaleCorePlaybackInput.bale_core_hold_scan_tick(
            ref _state,
            nowMs,
            origin,
            (byte)(duration.HasValue ? 1 : 0),
            duration.GetValueOrDefault(),
            out var target) != 0
            ? target
            : null;

    /// <summary>The release: the scan's target to seek to, or null for a plain tap.</summary>
    public double? Release() =>
        BaleCorePlaybackInput.bale_core_hold_scan_release(ref _state, out var target) != 0 ? target : null;
}
