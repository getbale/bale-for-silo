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

    private static readonly Lazy<SavedServerRegistry> ServerRegistry = new(LoadServers);

    /// <summary>The first read opens the app's session. When the list can't be read it throws, now and until the next start.</summary>
    public static SavedServerRegistry Servers => ServerRegistry.Value;

    private static SavedServerRegistry LoadServers()
    {
        var opened = AppSession.Open(DeviceIdentity.Current());
        Log.Info($"Server registry loaded servers={opened.Servers} accounts={opened.Accounts} pruned={opened.Pruned}");
        return AppSession.Servers;
    }

    /// <summary>The open account's last pick, not permission to open it automatically (ProfileLaunchPreferences.kt).</summary>
    public static string? ProfileId => Servers.ActiveAccount?.ProfileId;

    public static string? AccountName => Servers.ActiveAccount?.Username;

    /// <summary>
    /// The key a device-local per-profile preference uses: the profile id, plus the account for every account but the
    /// one migrated from the one-account layout (profile ids repeat across accounts, multi-account spec §5.1).
    /// </summary>
    public static string? ProfileScope(string? profileId) =>
        profileId is null ? null : Servers.ActiveAccount is { } account ? account.ProfileScope(profileId) : profileId;

    /// <summary>The library a multi-library tab is scoped to, per server, account, profile and tab (Skyline §8).</summary>
    public static string? GetLibraryScope(string? profileId, string tab)
    {
        if (Servers.ActiveAccount is not { } account) return null;
        // Only the account migrated from the first install-wide session may inherit its old scope.
        return StoredSettings.LibraryOfTab(account.ServerScope, profileId, tab, account.AdoptsLegacyData ? account.CredentialKey : null);
    }

    public static void SetLibraryScope(string? profileId, string tab, string libraryId)
    {
        if (Servers.ActiveAccount is { } account) StoredSettings.KeepLibraryOfTab(account.ServerScope, profileId, tab, libraryId);
    }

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
    public static bool HasCachedServerAccent(string server) => StoredSettings.ServerAccent(server) is not null;

    public static void CacheServerAccent(string server, string? accent) => StoredSettings.KeepServerAccent(server, accent);
}
