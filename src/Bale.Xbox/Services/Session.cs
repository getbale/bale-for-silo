#if DEBUG_SERVER
using Bale.Core;

namespace Bale.Xbox.Services;

/// <summary>
/// The app's session as the debug server uses it. Who is signed in and which profile acts is Rust's
/// (native/bale-native/src/app_abi/window/session.rs): this only follows. UI thread only.
/// </summary>
internal static class Session
{
    /// <summary>Of the server that is open. Null: there is none.</summary>
    public static SiloClient? Client { get; private set; }

    /// <summary>The open login, or who acts with it, is another one now.</summary>
    internal static void Follow()
    {
        var before = Client;
        Client = SiloClient.OfApp(before, DeviceIdentity.Current(), LayoutV2.LandingArtwork.Backdrop);
        if (!ReferenceEquals(before, Client)) before?.Dispose();
    }
}
#endif
