using Bale.Core.Connection;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>Which rating sources a server shows, as Rust reads it (native/bale-core/src/rating_sources.rs) and as C# did.</summary>
public class RustPortRatingSourcesDifferentialTests
{
    private const string Sources = """[{"source":"imdb","name":"IMDb"},{"source":"RT_critic"},{"source":""},{"source":null},{"name":"x"},{"source":"imdb"}]""";

    [Theory]
    [InlineData("""{"allowed":true,"state":"available","revision":"1","sources":$}""")]
    [InlineData("""{"allowed":false,"state":" Available ","sources":$}""")]
    [InlineData("""{"allowed":true,"state":"disabled","sources":$}""")]
    [InlineData("""{"allowed":true,"state":"not_configured","sources":$}""")]
    [InlineData("""{"allowed":true,"state":"unsupported","sources":$}""")]
    [InlineData("""{"allowed":true,"state":"later","sources":$}""")]
    [InlineData("""{"allowed":true,"state":"","sources":$}""")]
    [InlineData("""{"allowed":true,"state":null,"sources":$}""")]
    [InlineData("""{"allowed":true,"sources":$}""")]
    [InlineData("""{"state":"available","sources":null}""")]
    [InlineData("""{"state":"available","sources":[]}""")]
    [InlineData("""{"state":"available","sources":{}}""")]
    [InlineData("""{"state":"available"}""")]
    [InlineData("{}")]
    [InlineData("null")]
    [InlineData("")]
    public async Task TheSameSourcesAreShown(string answer)
    {
        using var server = new LoopbackApiServer(_ => (200, answer.Replace("$", Sources)));
        using var client = new SiloClient(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));
        var old = await RatingSourcesReference.ReadAsync(GeneratedClient.Of(client));
        Assert.Equal(old.Order(StringComparer.Ordinal), (await client.LibraryBrowse.RatingSources.RefreshAsync()).Order(StringComparer.Ordinal));
        Assert.Equal(server.Requests[0].Target, server.Requests[1].Target);
        Assert.Equal(2, server.Requests.Length);
    }
}
