using Bale.Core.Connection;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class BrowseFeedTests
{
    private static BrowseFeed Feed(string server = "silo.example.com")
    {
        ServerAddress.TryParse(server, out var address);
        return PlaybackTestSupport.CreateAt(address, new StubHandler()).Browse;
    }

    [Fact]
    public void RelativeArtworkKeepsServerSubpath() =>
        Assert.Equal("https://example.com/silo/api/v2/artwork/a.jpg", Feed("https://example.com/silo").Resolve("/api/v2/artwork/a.jpg")!.ToString());
}
