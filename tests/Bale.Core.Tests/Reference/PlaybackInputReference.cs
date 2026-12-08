using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference;

// Original C# implementations of PlaybackControlsState, PlaybackScrub, PlaybackHoldScan,
// PlaybackRemoteKeys.Action, PlaybackChapters.Target and PlaybackTransportDedup, kept for
// differential testing against the Rust port (docs/rust-port.md).

internal sealed class PlaybackControlsStateReference(long hideAfterMs = PlaybackControlsState.HideAfterMs)
{
    private long _lastInput;

    public bool Visible { get; private set; }

    public void Show(long nowMs)
    {
        Visible = true;
        _lastInput = nowMs;
    }

    public void Input(long nowMs)
    {
        if (Visible) _lastInput = nowMs;
    }

    public void Hide() => Visible = false;

    public bool ShouldHide(long nowMs, bool scrubbing) => Visible && !scrubbing && nowMs - _lastInput >= hideAfterMs;
}

internal sealed class PlaybackScrubReference
{
    public const double StepSeconds = 10;

    public double? Preview { get; private set; }

    public bool Active => Preview is not null;

    public double Nudge(double position, double? duration, bool forward)
    {
        var origin = Preview ?? position;
        var target = Math.Max(0, (double.IsFinite(origin) ? origin : 0) + (forward ? StepSeconds : -StepSeconds));
        if (duration is > 0 and { } end && double.IsFinite(end)) target = Math.Min(target, end);
        Preview = target;
        return target;
    }

    public double? Commit()
    {
        var target = Preview;
        Preview = null;
        return target;
    }

    public void Cancel() => Preview = null;
}

internal sealed class PlaybackHoldScanReference(long delayMs = PlaybackHoldScan.DelayMs, double rate = PlaybackHoldScan.ContentSecondsPerSecond)
{
    private int _direction;
    private long _pressedAt;
    private long _lastTick;

    public double? Target { get; private set; }

    public bool Held => _direction != 0;

    public int Direction => _direction;

    public void Press(bool forward, long nowMs)
    {
        _direction = forward ? 1 : -1;
        _pressedAt = _lastTick = nowMs;
        Target = null;
    }

    public double? Tick(long nowMs, double origin, double? duration)
    {
        if (_direction == 0 || nowMs - _pressedAt < delayMs) return null;
        if (Target is not { } current)
        {
            current = double.IsFinite(origin) ? Math.Max(0, origin) : 0;
            _lastTick = nowMs;
        }
        else current += _direction * rate * (nowMs - _lastTick) / 1000.0;
        _lastTick = nowMs;
        current = Math.Max(0, current);
        if (duration is > 0 and { } end && double.IsFinite(end)) current = Math.Min(current, end);
        Target = current;
        return current;
    }

    public double? Release()
    {
        var target = Target;
        _direction = 0;
        Target = null;
        return target;
    }
}

internal static class PlaybackRemoteKeysReference
{
    public static PlaybackKeyAction Action(int key, bool keyDown, bool firstDown, bool cleanPlayback = true,
        bool modifier = false)
    {
        PlaybackKeyAction FirstPress(PlaybackKeyAction action) =>
            keyDown && firstDown ? action : PlaybackKeyAction.ConsumeOnly;

        return key switch
        {
            PlaybackRemoteKeys.Space when modifier => PlaybackKeyAction.None,
            PlaybackRemoteKeys.Space when !cleanPlayback => PlaybackKeyAction.None,
            PlaybackRemoteKeys.Space => FirstPress(PlaybackKeyAction.PlayPause),
            PlaybackRemoteKeys.MediaPlayPause => FirstPress(PlaybackKeyAction.PlayPause),
            PlaybackRemoteKeys.MediaStop => FirstPress(PlaybackKeyAction.Stop),
            PlaybackRemoteKeys.GamepadLeftTrigger or PlaybackRemoteKeys.J or PlaybackRemoteKeys.MediaPreviousTrack => FirstPress(PlaybackKeyAction.SkipBack),
            PlaybackRemoteKeys.GamepadRightTrigger or PlaybackRemoteKeys.L or PlaybackRemoteKeys.MediaNextTrack => FirstPress(PlaybackKeyAction.SkipForward),
            PlaybackRemoteKeys.GamepadMenu => FirstPress(PlaybackKeyAction.OpenOptions),
            PlaybackRemoteKeys.GamepadLeftShoulder or PlaybackRemoteKeys.PageUp => FirstPress(PlaybackKeyAction.PreviousChapter),
            PlaybackRemoteKeys.GamepadRightShoulder or PlaybackRemoteKeys.PageDown => FirstPress(PlaybackKeyAction.NextChapter),
            _ when !cleanPlayback => PlaybackKeyAction.None,
            PlaybackRemoteKeys.GamepadA or PlaybackRemoteKeys.Enter => FirstPress(PlaybackKeyAction.Select),
            PlaybackRemoteKeys.Left or PlaybackRemoteKeys.Up or PlaybackRemoteKeys.Right or PlaybackRemoteKeys.Down
                or PlaybackRemoteKeys.GamepadDPadUp or PlaybackRemoteKeys.GamepadDPadDown or PlaybackRemoteKeys.GamepadDPadLeft or PlaybackRemoteKeys.GamepadDPadRight
                or PlaybackRemoteKeys.GamepadLeftThumbstickUp or PlaybackRemoteKeys.GamepadLeftThumbstickDown or PlaybackRemoteKeys.GamepadLeftThumbstickLeft
                or PlaybackRemoteKeys.GamepadLeftThumbstickRight => FirstPress(PlaybackKeyAction.RevealControls),
            _ => PlaybackKeyAction.None,
        };
    }
}

internal static class PlaybackChaptersReference
{
    public const double RestartWindowSeconds = 3;

    public static double? Target(IEnumerable<double?> starts, double position, bool forward)
    {
        var ordered = starts.OfType<double>().Where(start => double.IsFinite(start) && start >= 0)
            .Distinct().Order().ToList();
        if (ordered.Count == 0 || !double.IsFinite(position)) return null;
        if (forward)
        {
            foreach (var start in ordered)
                if (start > position + 0.5) return start;
            return null;
        }

        var current = ordered.LastOrDefault(start => start <= position + 0.5, double.NaN);
        if (!double.IsNaN(current) && position - current > RestartWindowSeconds) return current;
        var previous = ordered.LastOrDefault(start => start < (double.IsNaN(current) ? position : current) - 0.001, double.NaN);
        if (!double.IsNaN(previous)) return previous;
        return position > 0.5 ? 0 : null;
    }
}

internal sealed class PlaybackTransportDedupReference(long windowMs = 500)
{
    private long _lastKey = long.MinValue / 2;
    private long _lastSystem = long.MinValue / 2;

    public bool AcceptKey(long nowMs)
    {
        if (nowMs - _lastSystem < windowMs) return false;
        _lastKey = nowMs;
        return true;
    }

    public bool AcceptSystem(long nowMs)
    {
        if (nowMs - _lastKey < windowMs) return false;
        _lastSystem = nowMs;
        return true;
    }
}
