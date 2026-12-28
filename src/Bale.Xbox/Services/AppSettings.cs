using Bale.Core.Connection;

namespace Bale.Xbox.Services;

/// <summary>The saved servers and accounts, and what this device keeps for the open one.</summary>
internal static class AppSettings
{
    /// <summary>Read when the window asks for its first page. When the list can't be read its reads throw, until the next start.</summary>
    public static SavedServerRegistry Servers => AppSession.Servers;

    /// <summary>
    /// The key a device-local per-profile preference uses: the profile id, plus the account for every account but the
    /// one migrated from the one-account layout (profile ids repeat across accounts, multi-account spec §5.1).
    /// </summary>
    public static string? ProfileScope(string? profileId) =>
        profileId is null ? null : Servers.ActiveAccount is { } account ? account.ProfileScope(profileId) : profileId;
}
