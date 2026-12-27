using Bale.Core.Native;

namespace Bale.Core.Settings;

/// <summary>The files in the app's private folder that C# opens itself (native/bale-core/src/app_storage/names.rs).</summary>
public static class StoredFiles
{
    /// <summary>What the player must still tell the server.</summary>
    public static string Journal =>
        BaleCoreNative.Call("storage.journal_path", static _ => { }, BaleCoreJson.Default.String);
}
