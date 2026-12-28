using Bale.Core.Connection;

namespace Bale.Xbox.Services;

/// <summary>The saved servers and accounts, and what this device keeps for the open one.</summary>
internal static class AppSettings
{
    /// <summary>Read when the window asks for its first page. When the list can't be read its reads throw, until the next start.</summary>
    public static SavedServerRegistry Servers => AppSession.Servers;
}
