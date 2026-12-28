using System.Runtime.InteropServices;
using System.Text.Json;

namespace Bale.Xbox.Services;

/// <summary>
/// The connection as the player needs it, and when a film is there. What Windows says of the network, and when the connection to the
/// server is read and tested, is Rust's (native/bale-native/src/console/network.rs, native/bale-core/src/connection_speed.rs); the
/// player's starts go by what it knows. Any thread.
/// </summary>
internal static partial class ConnectionSpeedService
{
    private const string Library = "bale_native.dll";
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_console_is_offline();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_console_network_changes();
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_film(int isThere);

    /// <summary>
    /// The device has no network connection, as of the last network change (read as the shell comes, then on each change, so
    /// the player can ask every tick). It holds a playback start budget: an outage never ends playback by itself.
    /// </summary>
    internal static bool DeviceOffline => bale_console_is_offline() != 0;

    /// <summary>
    /// Network changes since the shell came. A plan that played across one omits its throughput_kbps: the server files a
    /// sample under the connection of the request that delivers it (buffering-quality design, "Playback samples").
    /// </summary>
    internal static int NetworkChanges => bale_console_network_changes();

    /// <summary>Media started loading or playing: no automatic test, and a running one measured nothing.</summary>
    internal static void MediaStarting() => bale_app_window_film(1);

    internal static void MediaEnded() => bale_app_window_film(0);

    /// <summary>The buffering-quality mode decides a start's learned_limit; a start never waits for this read.</summary>
    internal static async void ReadPlaybackSettings()
    {
        if (Session.Client is not { } client) return;
        try { await client.Settings.RefreshAsync().ConfigureAwait(false); }
        catch (Exception ex) { Log.Info($"connection speed: settings read failed ({ex.GetType().Name})"); }
    }

    /// <summary>What Rust knows of the connection is something else now.</summary>
    internal static void Follow(JsonElement known) => Session.Client?.Playback.Speed.Follow(known);
}
