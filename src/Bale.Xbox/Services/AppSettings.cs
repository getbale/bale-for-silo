using Bale.Core.Connection;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>The saved servers and accounts, and what this device keeps for the open one.</summary>
internal static class AppSettings
{
    // repository/SequencedPlayback.kt binds recovery to the saved login, not rotating refresh tokens.
    public static string PlaybackLoginId => StoredSettings.PlaybackLogin(PlaybackAccount);

    // The open account's own login, so two accounts on one server never share playback recovery.
    private static string PlaybackAccount => Servers.ActiveAccount?.ServerScope
        ?? throw new InvalidOperationException("Playback needs a saved account.");

    /// <summary>Read when the window asks for its first page. When the list can't be read its reads throw, until the next start.</summary>
    public static SavedServerRegistry Servers => AppSession.Servers;
}
