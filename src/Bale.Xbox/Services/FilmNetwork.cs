using Bale.Core.Playback;
using Windows.Networking.Connectivity;
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>Keeps the film reader's knowledge of the network (<see cref="FilmServers"/>) in step with the app.</summary>
internal static class FilmNetwork
{
    private static readonly Lock Gate = new();
    private static string? _network;

    /// <summary>Once, when the app starts, away from the UI thread: no film opens this early.</summary>
    internal static void Start() => _ = Task.Run(() =>
    {
        FilmServers.Restore(Path.Combine(ApplicationData.Current.LocalFolder.Path, "film-servers.v1.json"));
        _network = CurrentNetwork();
        NetworkInformation.NetworkStatusChanged += _ => ReadNetwork();
    });

    /// <summary>Windows also reports a change of the link's cost or strength. Only another network counts, not a gap in this one.</summary>
    private static void ReadNetwork()
    {
        lock (Gate)
        {
            if (CurrentNetwork() is not { } network || network == _network) return;
            var first = _network is null;
            _network = network;
            if (first) return;
        }
        Log.Info("film network: another network");
        FilmServers.NetworkChanged();
    }

    /// <summary>Null while there is none, or when Windows can't say.</summary>
    private static string? CurrentNetwork()
    {
        try
        {
            return NetworkInformation.GetInternetConnectionProfile()?.NetworkAdapter is { } adapter
                ? $"{adapter.NetworkAdapterId}/{adapter.NetworkItem?.NetworkId}" : null;
        }
        catch { return null; }
    }
}
