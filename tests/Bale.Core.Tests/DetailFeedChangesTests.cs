namespace Bale.Core.Tests;

/// <summary>
/// The C# side of what is kept of a title. What counts as a change, and what a page's reads and a start of the player wait for,
/// is tested in native/bale-core/src/title_calls/memory/tests.rs.
/// </summary>
public sealed class DetailFeedChangesTests
{
    /// <summary>One title's files can differ by the library it is opened from, so each has a place of its own; what is dropped is all of them.</summary>
    [Fact]
    public async Task ATitleIsKeptForEachLibrary()
    {
        using var server = new LoopbackApiServer(request => (200,
            $$"""{"content_id":"film","type":"movie","title":"{{request.Query.GetValueOrDefault("library_id", "all")}}","versions":[{"file_id":"1"}]}"""));
        using var client = GridFeedTests.SignedIn(server);
        var feed = client.Detail;
        for (var round = 1; round <= 2; round++)
        {
            for (var time = 0; time < 2; time++)
            {
                foreach (var library in new[] { null, "7", "8" })
                {
                    var title = await feed.GetAsync("film", library);
                    Assert.Equal((library ?? "all", library), (title.Title, title.LibraryId));
                }
            }
            Assert.Equal(3 * round, server.Requests.Length);
            feed.Forget("film");
        }
    }
}
