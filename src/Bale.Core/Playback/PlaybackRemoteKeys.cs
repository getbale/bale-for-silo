using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>The player's intent for one controller, remote or keyboard key.</summary>
public enum PlaybackKeyAction
{
    /// <summary>Not a player key: focus navigation and other handlers get it.</summary>
    None,
    /// <summary>Media Play/Pause, or Space on clean playback: toggle.</summary>
    PlayPause,
    /// <summary>A / Enter on clean playback: reveal the controls or activate the timed intro pill.</summary>
    Select,
    /// <summary>The D-pad on clean playback: show the controls; the press does nothing else.</summary>
    RevealControls,
    SkipBack,
    SkipForward,
    PreviousChapter,
    NextChapter,
    /// <summary>The Menu button: open (or close) the Options panel (TvPlayerRemoteKeyAction.kt OpenSettingsHud).</summary>
    OpenOptions,
    Stop,
    /// <summary>A player key's repeat or key-up half: swallowed so nothing acts on it twice.</summary>
    ConsumeOnly,
}

/// <summary>
/// The player's key map. Media keys follow TvPlayerRemoteKeyAction.kt (first press acts, repeats and
/// key-up are swallowed). The controller map is Bale's own (AGENTS.md, deviations): the D-pad and A
/// reveal the controls, triggers skip 10 s back / 30 s forward, bumpers move
/// between chapters. While the controls (or another focus-owning surface) are up, the D-pad and A
/// belong to focus navigation; the dedicated transport keys act in every state.
/// </summary>
public static class PlaybackRemoteKeys
{
    // Windows.System.VirtualKey values; the media keys have no named VirtualKey member.
    public const int Enter = 13;
    public const int Space = 32;
    public const int PageUp = 33;
    public const int PageDown = 34;
    public const int Left = 37;
    public const int Up = 38;
    public const int Right = 39;
    public const int Down = 40;
    public const int J = 74;
    public const int L = 76;
    public const int MediaNextTrack = 176;
    public const int MediaPreviousTrack = 177;
    public const int MediaStop = 178;
    public const int MediaPlayPause = 179;
    public const int GamepadA = 195;
    public const int GamepadMenu = 207;
    public const int GamepadRightShoulder = 199;
    public const int GamepadLeftShoulder = 200;
    public const int GamepadLeftTrigger = 201;
    public const int GamepadRightTrigger = 202;
    public const int GamepadDPadUp = 203;
    public const int GamepadDPadDown = 204;
    public const int GamepadDPadLeft = 205;
    public const int GamepadDPadRight = 206;
    public const int GamepadLeftThumbstickUp = 211;
    public const int GamepadLeftThumbstickDown = 212;
    public const int GamepadLeftThumbstickRight = 213;
    public const int GamepadLeftThumbstickLeft = 214;

    /// <param name="key">The virtual key.</param>
    /// <param name="keyDown">True for key-down, false for key-up.</param>
    /// <param name="firstDown">A key-down that is not an auto-repeat.</param>
    /// <param name="cleanPlayback">No controls or other focus-owning surface on screen.</param>
    /// <param name="modifier">Ctrl/Alt/Windows held: Space is then a system shortcut.</param>
    public static PlaybackKeyAction Action(int key, bool keyDown, bool firstDown, bool cleanPlayback = true,
        bool modifier = false) =>
        (PlaybackKeyAction)BaleCorePlaybackInput.bale_core_remote_key_action(
            key,
            (byte)(keyDown ? 1 : 0),
            (byte)(firstDown ? 1 : 0),
            (byte)(cleanPlayback ? 1 : 0),
            (byte)(modifier ? 1 : 0));
}

/// <summary>Bumper chapter jumps.</summary>
public static class PlaybackChapters
{
    /// <summary>Back within this many seconds of a chapter's start goes to the chapter before it.</summary>
    public const double RestartWindowSeconds = 3;

    /// <summary>
    /// Next: the first chapter that starts after the position (none: no jump). Previous: the start of
    /// the current chapter, or of the one before when the position is within
    /// <see cref="RestartWindowSeconds"/> of the current start (the start of the title before the
    /// first chapter). Null when there is nowhere to go.
    /// </summary>
    public static unsafe double? Target(IEnumerable<double?> starts, double position, bool forward)
    {
        var flat = starts is ICollection<double?> coll
            ? new double[coll.Count]
            : null;
        if (flat is not null)
        {
            var i = 0;
            foreach (var s in starts)
                flat[i++] = s ?? double.NaN;
        }
        else
        {
            var list = new List<double>();
            foreach (var s in starts)
                list.Add(s ?? double.NaN);
            flat = list.ToArray();
        }

        fixed (double* ptr = flat)
        {
            return BaleCorePlaybackInput.bale_core_chapters_target(
                ptr,
                (nuint)flat.Length,
                position,
                (byte)(forward ? 1 : 0),
                out var target) != 0
                ? target
                : null;
        }
    }
}

/// <summary>
/// The media remote's Play/Pause can arrive twice on a console: as a key and through the system
/// media controls. A toggle and an explicit Play/Pause from the other route within the window are
/// one press, so the second is dropped (otherwise a pause would immediately resume).
/// </summary>
public sealed class PlaybackTransportDedup
{
    private NativeTransportDedupState _state;

    public PlaybackTransportDedup(long windowMs = 500)
    {
        BaleCorePlaybackInput.bale_core_transport_dedup_init(ref _state, windowMs);
    }

    /// <summary>A Play/Pause key press at <paramref name="nowMs"/>; false when the system route just acted.</summary>
    public bool AcceptKey(long nowMs) =>
        BaleCorePlaybackInput.bale_core_transport_dedup_accept_key(ref _state, nowMs) != 0;

    /// <summary>A system media control Play or Pause; false when a key just acted.</summary>
    public bool AcceptSystem(long nowMs) =>
        BaleCorePlaybackInput.bale_core_transport_dedup_accept_system(ref _state, nowMs) != 0;
}
