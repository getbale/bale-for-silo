using System.Runtime.InteropServices;
using System.Text.Json;
using Bale.Core.Native;
using Windows.Networking.Connectivity;

namespace Bale.Xbox.Services;

/// <summary>
/// What Windows says of the network, and when a film is there. When the connection to the server is read and tested is Rust's
/// (native/bale-core/src/connection_speed.rs); the player's starts go by what it knows. Any thread.
/// </summary>
internal static unsafe partial class ConnectionSpeedService
{
    private const string Library = "bale_native.dll";
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_network_changed();
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_film(int isThere);

    private static bool _started;
    private static int _networkChanges, _offline;

    /// <summary>UI thread, as the shell comes.</summary>
    internal static void Start()
    {
        if (_started) return;
        _started = true;
        ReadOffline();
        NetworkInformation.NetworkStatusChanged += _ =>
        {
            Interlocked.Increment(ref _networkChanges);
            ReadOffline();
            bale_app_window_network_changed();
        };
    }

    /// <summary>
    /// The device has no network connection, as of the last network change (read once at start, then on each change, so
    /// the player can ask every tick). It holds a playback start budget: an outage never ends playback by itself.
    /// </summary>
    internal static bool DeviceOffline => Volatile.Read(ref _offline) != 0;

    private static void ReadOffline()
    {
        bool offline;
        try
        {
            // Any profile with at least local access counts: a server on the LAN needs no internet.
            offline = !NetworkInformation.GetConnectionProfiles().Any(profile => profile.GetNetworkConnectivityLevel()
                is NetworkConnectivityLevel.LocalAccess or NetworkConnectivityLevel.ConstrainedInternetAccess
                or NetworkConnectivityLevel.InternetAccess);
        }
        // A platform that cannot report the link is not known to be offline.
        catch { offline = false; }
        Volatile.Write(ref _offline, offline ? 1 : 0);
    }

    /// <summary>
    /// Network changes seen since launch. A plan that played across one omits its throughput_kbps: the server files a
    /// sample under the connection of the request that delivers it (buffering-quality design, "Playback samples").
    /// </summary>
    internal static int NetworkChanges => Volatile.Read(ref _networkChanges);

    /// <summary>Media started loading or playing: no automatic test, and a running one measured nothing.</summary>
    internal static void MediaStarting() => bale_app_window_film(1);

    internal static void MediaEnded() => bale_app_window_film(0);

    /// <summary>What a check of the connection goes by.</summary>
    internal static byte[] Network()
    {
        var (metered, transport) = Link();
        return WindowAnswer.Network(metered, transport);
    }

    /// <summary>The buffering-quality mode decides a start's learned_limit; a start never waits for this read.</summary>
    internal static async void ReadPlaybackSettings()
    {
        if (Session.Client is not { } client) return;
        try { await client.Settings.RefreshAsync().ConfigureAwait(false); }
        catch (Exception ex) { Log.Info($"connection speed: settings read failed ({ex.GetType().Name})"); }
    }

    /// <summary>What Rust knows of the connection is something else now.</summary>
    internal static void Follow(JsonElement known) => Session.Client?.Playback.Speed.Follow(known);

    /// <summary>Metered (or expensive/roaming/cellular) and the transport the results report.</summary>
    private static (bool Metered, string Transport) Link()
    {
        try
        {
            var profile = NetworkInformation.GetInternetConnectionProfile();
            if (profile is null) return (false, "other");
            var cost = profile.GetConnectionCost();
            var metered = cost.NetworkCostType is NetworkCostType.Fixed or NetworkCostType.Variable
                || cost.Roaming || cost.OverDataLimit || profile.IsWwanConnectionProfile;
            var transport = profile.IsWlanConnectionProfile ? "wifi"
                : profile.IsWwanConnectionProfile ? "cellular"
                : profile.NetworkAdapter?.IanaInterfaceType == 6 ? "ethernet" : "other";
            return (metered, transport);
        }
        catch
        {
            // A platform that can't report the link treats it as unmetered.
            return (false, "other");
        }
    }
}
