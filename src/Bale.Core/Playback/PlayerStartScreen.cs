namespace Bale.Core.Playback;

/// <summary>
/// The player's start screen (from Play until the first frame). Until playback has started only leaving acts:
/// the playback controls, transport and Options stay closed (Back is handled outside the key map). The art the
/// screen first shows stays put: once a logo is up it is never swapped out or dropped before the first frame.
/// </summary>
public sealed class PlayerStartScreen
{
    /// <summary>A logo is on screen (the text title is hidden).</summary>
    public bool LogoShown { get; private set; }

    /// <summary>The key action to run: before the first frame every player action except Stop is swallowed.</summary>
    public static PlaybackKeyAction Gate(PlaybackKeyAction action, bool playbackStarted) =>
        playbackStarted || action is PlaybackKeyAction.None or PlaybackKeyAction.Stop ? action : PlaybackKeyAction.ConsumeOnly;

    /// <summary>True when a decoded logo may go up now; false once one is already shown (keep it, no swap).</summary>
    public bool AcceptLogo()
    {
        if (LogoShown) return false;
        LogoShown = true;
        return true;
    }

    /// <summary>The start screen closed: the next start chooses its art afresh.</summary>
    public void Reset() => LogoShown = false;
}
