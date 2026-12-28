namespace Bale.Core.Connection;

/// <summary>What the host reads of the app's session, which is Rust's (native/bale-core/src/app_session.rs).</summary>
public static class AppSession
{
    public static SavedServerRegistry Servers => SavedServerRegistry.OfApp;
}
