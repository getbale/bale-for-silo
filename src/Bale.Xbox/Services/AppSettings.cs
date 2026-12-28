using Bale.Core.Auth;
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

    /// <summary>
    /// Read when the window asks for the accounts, at the app's start. When the list can't be read its reads throw, until the next start.
    /// </summary>
    public static SavedServerRegistry Servers => AppSession.Servers;

    /// <summary>The open account's last pick, not permission to open it automatically (ProfileLaunchPreferences.kt).</summary>
    public static string? ProfileId => Servers.ActiveAccount?.ProfileId;

    public static string? AccountName => Servers.ActiveAccount?.Username;

    /// <summary>
    /// The key a device-local per-profile preference uses: the profile id, plus the account for every account but the
    /// one migrated from the one-account layout (profile ids repeat across accounts, multi-account spec §5.1).
    /// </summary>
    public static string? ProfileScope(string? profileId) =>
        profileId is null ? null : Servers.ActiveAccount is { } account ? account.ProfileScope(profileId) : profileId;

    // SignInServer.kt / ServerBranding.kt cache the public name per server, including after sign-out.
    public static string? GetServerName(string server) =>
        ServerAddress.TryParse(server, out var address) && Servers.Find(address)?.FetchedName is { } name ? name : StoredSettings.ServerName(server);

    public static ServerBranding GetServerBranding(Uri server)
    {
        var url = ServerAddress.ToBaseUrl(server);
        return new ServerBranding(GetServerName(url), ServerBranding.ResolveAsset(server, StoredSettings.ServerMark(url)),
            StoredSettings.ServerAccent(url));
    }

    public static void SetServerBranding(string server, ServerBranding branding)
    {
        if (branding.ServerName is { } name)
        {
            StoredSettings.KeepServerName(server, name);
            Servers.LearnName(server, name);
        }
        StoredSettings.KeepServerMark(server, branding.MarkUrl?.AbsoluteUri);
        CacheServerAccent(server, branding.AccentColor);
    }

    // An empty value records a successful fetch from a server that has no accent configured.
    public static void CacheServerAccent(string server, string? accent) => StoredSettings.KeepServerAccent(server, accent);
}
