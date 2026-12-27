using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// What the film reader (native/bale-core/src/film_reader.rs) knows beyond one film: which servers have HTTP/3. Kept between
/// two starts of the app, or the first film after each start would open over HTTP/2. The file names hosts the viewer uses, so
/// it is private like the sign-ins and goes with them (sign_ins.rs), and nothing logs any of it. Rust reads it when the app
/// starts (film_network.rs).
/// </summary>
public static class FilmServers
{
    /// <summary>
    /// Writes the list if there is news. Each film does so when it closes; the app before Windows suspends it. It can only lose
    /// that head start, so it never throws.
    /// </summary>
    public static void Save()
    {
        try { BaleCoreNative.Call("film_servers.save", (string?)null, BaleCoreJson.Default.String, BaleCoreJson.Default.String); }
        catch (Exception) { }
    }
}
