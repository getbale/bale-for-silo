using System.Net;
using System.Text.Json;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>What bale-cli asks the API itself: a setting's value, and the catalogue's pages.</summary>
public sealed class CliHttpTests
{
    [Fact]
    public async Task ASettingIsWrittenAndClearedAsTheClientsProfile()
    {
        using var server = LoopbackApiServer.InOrder("{}", new LoopbackApiAnswer(204));
        using var client = Create(server);
        await CliHttp.ApiAsync<JsonElement>(client, HttpMethod.Put, "/api/v2/settings/values/ui.title_art?scope=profile", """{"value":false}""", default);
        await CliHttp.ApiAsync<JsonElement>(client, HttpMethod.Delete, "/api/v2/settings/values/ui.title_art?scope=profile", null, default);
        Assert.Equal(["PUT {\"value\":false}", "DELETE "], server.Requests.Select(request => $"{request.Method} {request.Body}"));
        Assert.Equal("application/json", server.Requests[0].Headers["Content-Type"]);
        Assert.All(server.Requests, request =>
        {
            Assert.Equal("/api/v2/settings/values/ui.title_art?scope=profile", request.Target);
            Assert.Equal("Bearer test-access", request.Headers["Authorization"]);
            Assert.Equal("profile", request.Headers["X-Profile-Id"]);
            Assert.Equal("application/json", request.Headers["Accept"]);
        });
    }

    [Fact]
    public async Task ACataloguePageIsReadAsFarAsItIsCounted()
    {
        using var server = LoopbackApiServer.InOrder("""
            {"items":[{"content_id":"a","overlay_summary":{"container":"mkv","hdr":"DV"}},{"content_id":"b"}],"total":2,
             "page":{"has_more":true,"next_cursor":"c/1="}}
            """);
        using var client = Create(server);
        var page = await CliHttp.ApiAsync<CatalogTitles>(client, HttpMethod.Get, "/api/v2/catalog", null, default);
        Assert.Equal(["mkv", null], page!.Items!.Select(title => title.OverlaySummary?.Container));
        Assert.Equal(2, page.Total);
        Assert.Equal(new CatalogTitles.Position(true, "c/1="), page.Page);
    }

    [Theory]
    [InlineData("""{"title":"Not found","detail":"No such setting","status":404}""", "Server said 404: Not found. No such setting")]
    [InlineData("<html>", "Server said 404.")]
    [InlineData("[]", "Server said 404.")]
    [InlineData("", "Server said 404.")]
    public async Task ARefusalSaysWhatTheServerSaid(string body, string words)
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer(404, body));
        using var client = Create(server);
        var refused = await Assert.ThrowsAsync<HttpRequestException>(() => CliHttp.ApiAsync<JsonElement>(client, HttpMethod.Get, "/api/v2/catalog", null, default));
        Assert.Equal((HttpStatusCode.NotFound, words), (refused.StatusCode, refused.Message));
        Assert.Single(server.Requests);
    }
}
