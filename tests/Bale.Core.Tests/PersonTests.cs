using System.Net;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>Who a cast credit is (GridFeed.ResolvePersonAsync). A person's page is native/bale-app's person_page.</summary>
public class PersonLookupTests
{
    [Fact]
    public async Task CastWithPersonIdDoesNotSearch()
    {
        using var silo = new TestSilo();
        Assert.Equal("opaque-id", await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null) { PersonId = "opaque-id" }));
        Assert.Empty(silo.Requests);
    }

    [Fact]
    public async Task CastLookupPrefersExactCaseInsensitiveNameThenServerFirstResult()
    {
        using var silo = new TestSilo(
            """{"items":[{"id":"first","name":"Similar Name"},{"id":"exact","name":"NAME"}]}""",
            """{"items":[{"id":"first","name":"Similar Name"},{"id":"second","name":"Other"}]}""");
        Assert.Equal("exact", await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null)));
        Assert.Equal("first", await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null) { PersonId = " " }));
        Assert.Equal("Name", silo.Requests[0].Query["q"]);
        Assert.Equal("20", silo.Requests[0].Query["limit"]);
    }

    [Theory]
    [InlineData("{\"items\":[]}")]
    [InlineData("{\"items\":[{\"id\":\"partial\",\"name\":\"Name\"}],\"page\":{\"has_more\":true,\"next_cursor\":\"next\"}}")]
    public async Task UnresolvedAndPartialCastSearchesDoNotNavigate(string response)
    {
        using var silo = new TestSilo(response);
        Assert.Null(await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null)));
    }

    [Fact]
    public async Task FailedCastLookupIsHarmless()
    {
        using var silo = new TestSilo().Enqueue("""{"status":403}""", HttpStatusCode.Forbidden);
        Assert.Null(await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null)));
    }
}
