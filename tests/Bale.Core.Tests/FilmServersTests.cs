using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// The list of servers with HTTP/3 is private like a sign-in: no trace may stay behind. That it survives a restart is
/// tested in native/bale-core/src/film_reader/known_servers/tests.rs.
/// </summary>
public sealed class FilmServersTests
{
    [Fact]
    public void NothingStaysBehindAndNothingThrows()
    {
        var folder = Directory.CreateTempSubdirectory("bale-film-servers");
        try
        {
            var path = Path.Combine(folder.FullName, "film-servers.v1.json");
            File.WriteAllText(path, "damaged");
            FilmServers.Restore(path);
            FilmServers.Save();
            FilmServers.NetworkChanged();
            FilmServers.Forget();
            Assert.Empty(folder.GetFileSystemInfos());
        }
        finally { folder.Delete(recursive: true); }
    }
}
