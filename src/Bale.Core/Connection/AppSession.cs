using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>What the host reads of the app's session, which is Rust's (native/bale-core/src/app_session.rs).</summary>
public static class AppSession
{
    public static SavedServerRegistry Servers => SavedServerRegistry.OfApp;

    /// <summary>What the server says it runs, for logs and the debug server only.</summary>
    public static string? ServerVersion => BaleCoreConnection.KnownSession()?.ServerVersion;

    /// <summary>The address of the server that is open; null when there is none.</summary>
    internal static Uri? Server => BaleCoreConnection.KnownSession()?.Server is { } server ? new Uri(server) : null;

    /// <summary>Only on screen the app looks whether its server is there.</summary>
    public static void SetOnScreen(bool isOnScreen) => BaleCoreConnection.Ask("app.set_on_screen", isOnScreen);
}
