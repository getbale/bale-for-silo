using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// That the list survives a restart, and that no trace of it stays behind, is tested in
/// native/bale-core/src/film_reader/known_servers/tests.rs.
/// </summary>
public sealed class FilmServersTests
{
    [Fact]
    public void NothingThrows()
    {
        // Outside the app there is no folder for it.
        FilmServers.Restore();
        FilmServers.Save();
        FilmServers.NetworkChanged();
    }
}
