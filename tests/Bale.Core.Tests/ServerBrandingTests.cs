using Bale.Core.Auth;

namespace Bale.Core.Tests;

public class ServerBrandingTests
{
    [Fact]
    public async Task PublicBrandingIncludesTheAccentAndResolvedMarkWithoutCredentials()
    {
        using var server = LoopbackApiServer.InOrder("""{"server_name":" Family Media ","mark_url":" /assets/mark.png ","accent_color":"#123"}""");

        var branding = await ServerBranding.FetchAsync(new Uri(server.Uri, "silo/"));

        Assert.Equal("Family Media", branding!.ServerName);
        Assert.Equal(server.Uri + "silo/assets/mark.png", branding.MarkUrl!.AbsoluteUri);
        Assert.Equal("#123", branding.AccentColor);
        var request = Assert.Single(server.Requests);
        Assert.Equal("/silo/api/v2/theme/branding", request.Target);
        Assert.False(request.Headers.ContainsKey("Authorization"));
    }

    [Theory]
    [InlineData("assets/mark.png", "https://media.example.com/silo/assets/mark.png")]
    [InlineData("/assets/mark.png", "https://media.example.com/silo/assets/mark.png")]
    [InlineData("https://media.example.com:443/mark.png", "https://media.example.com/mark.png")]
    [InlineData("https://MEDIA.EXAMPLE.COM/mark.png", "https://media.example.com/mark.png")]
    public void ResolvesOnlySameOriginHttpAssets(string value, string expected)
    {
        Assert.Equal(expected, ServerBranding.ResolveAsset(new Uri("https://media.example.com/silo/"), value)!.AbsoluteUri);
    }

    [Theory]
    [InlineData(null)]
    [InlineData(" ")]
    [InlineData("https://other.example.com/mark.png")]
    [InlineData("http://media.example.com/mark.png")]
    [InlineData("https://media.example.com:8443/mark.png")]
    [InlineData("file:///mark.png")]
    [InlineData("data:image/png;base64,AAAA")]
    [InlineData("https://user:password@media.example.com/mark.png")]
    public void DropsUntrustedOrMissingAssets(string? value)
    {
        Assert.Null(ServerBranding.ResolveAsset(new Uri("https://media.example.com/silo/"), value));
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("{\"mark_url\":null}")]
    [InlineData("{\"mark_url\":42}")]
    [InlineData("{\"mark_url\":\"https://other.example.com/mark.png\"}")]
    public async Task AMissingOrRejectedMarkIsNone(string document)
    {
        using var silo = LoopbackApiServer.InOrder(document);
        var branding = await ServerBranding.FetchAsync(silo.Uri);
        Assert.NotNull(branding);
        Assert.Null(branding.MarkUrl);
        Assert.Null(branding.ServerName);
    }

    [Theory]
    [InlineData("{\"server_name\":\" \"}")]
    [InlineData("{\"server_name\":null}")]
    [InlineData("{\"server_name\":42}")]
    [InlineData("[]")]
    [InlineData("not JSON")]
    public async Task ANameThatIsNoneLeavesTheSavedOne(string document)
    {
        using var silo = LoopbackApiServer.InOrder(document);

        Assert.Null((await ServerBranding.FetchAsync(silo.Uri))?.ServerName);
        Assert.Single(silo.Requests);
    }

    [Fact]
    public async Task WithoutAServerThereIsNone()
    {
        using var nobody = new LoopbackRefusingPort();

        Assert.Null(await ServerBranding.FetchAsync(nobody.Uri));
    }

    [Fact]
    public async Task LeavingTheScreenEndsIt()
    {
        using var server = LoopbackApiServer.InOrder("{}");
        using var cancellation = new CancellationTokenSource();
        cancellation.Cancel();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => ServerBranding.FetchAsync(server.Uri, cancellation.Token));
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task UnavailableBrandingDoesNotBlockTheFallback()
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer(404, "{}"));

        Assert.Null(await ServerBranding.FetchAsync(server.Uri));
    }
}
