using Bale.Core.Connection;
using Bale.Core.Native;

namespace Bale.Core.Settings;

/// <summary>The files in the app's private folder that C# opens itself (native/bale-core/src/app_storage/names.rs).</summary>
public static class StoredFiles
{
    /// <summary>What the player must still tell the server.</summary>
    public static string Journal => Path("journal");

    /// <summary>
    /// The saved servers and accounts. The one-account list and the session before it are only read; each server with a vault
    /// session becomes one account that keeps its EXACT vault usernames, so nobody has to sign in again.
    /// </summary>
    public static SavedServerRegistry OpenServers()
    {
        var migration = new SavedServerMigration(new FileSavedServerStorage(Path("servers_v1")).Read(),
            StoredSettings.LegacySession, StoredSignIns.HasSession);
        return new SavedServerRegistry(new FileSavedServerStorage(Path("servers")), migration);
    }

    private static string Path(string file) =>
        BaleCoreNative.Call("storage.path", file, BaleCoreJson.Default.String, BaleCoreJson.Default.String);
}
