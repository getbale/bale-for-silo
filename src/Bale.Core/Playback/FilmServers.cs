using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// What the film reader (native/bale-core/src/film_reader.rs) knows beyond one film: which servers have HTTP/3. Kept between
/// two starts of the app, or the first film after each start would open over HTTP/2. The file names hosts the viewer uses, so
/// it is private like the sign-ins and goes with them, and nothing here logs any of it.
/// Every call can only lose that head start, so none of them throws.
/// </summary>
public static class FilmServers
{
    /// <summary>Reads the list at the app's start; it is kept there from then on. A damaged one counts as empty.</summary>
    public static void Restore(string path) => Tell("film_servers.open", path);

    /// <summary>Writes the list if there is news. Each film does so when it closes; the app before Windows suspends it.</summary>
    public static void Save() => Tell("film_servers.save");

    /// <summary>Deletes the list: a sign-in left this device.</summary>
    public static void Forget() => Tell("film_servers.forget");

    /// <summary>The device is on another network, where the kept connections are dead and HTTP/3 may not get through.</summary>
    public static void NetworkChanged() => Tell("film_network.changed");

    private static void Tell(string call, string? argument = null)
    {
        try { BaleCoreNative.Call(call, argument, BaleCoreJson.Default.String, BaleCoreJson.Default.String); }
        catch (Exception) { }
    }
}
