using Bale.Core.Playback;

namespace Bale.Core.Detail;

/// <summary>
/// Display resolution matching for Auto version choice, a deliberate deviation from the official
/// apps (PlaybackVersionSelector.kt / DetailVersionSelection.swift), which take the highest
/// resolution whatever the display. On by default; the settings toggle (0.2.x) clears it to get
/// the official behaviour back. See docs/player-plan.md "Display resolution matching".
/// </summary>
/// <param name="DisplayMaxHeight">Height of the connected display's largest HDMI mode.</param>
/// <param name="VideoDecode">The decode claims the player sends, so a pick the server would
/// transcode loses to one it can play as it is.</param>
public sealed record DisplayVersionMatch(int DisplayMaxHeight, IReadOnlyList<VideoDecodeCapability> VideoDecode)
{
    private static DisplayVersionMatch? _current;

    /// <summary>
    /// Set by Rust from the connected display (native/bale-native/src/console/claims.rs), on the UI thread. Null gives the
    /// official highest-first Auto: matching turned off, or the display modes could not be read.
    /// </summary>
    public static DisplayVersionMatch? Current
    {
        get => Volatile.Read(ref _current);
        set => Volatile.Write(ref _current, value);
    }
}
