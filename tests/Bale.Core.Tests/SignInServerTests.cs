using Bale.Core.Auth;

namespace Bale.Core.Tests;

public class SignInServerTests
{
    [Theory]
    [InlineData("https://media.example.com/", "  Family Media  ", "Family Media", "media.example.com", true)]
    [InlineData("https://media.example.com:8443/silo/", null, "media.example.com:8443", "media.example.com:8443", true)]
    [InlineData("http://media.example.com/", " ", "media.example.com", "media.example.com", false)]
    public void UsesTheSavedNameOrHostAndMarksOnlyHttpsSecure(string address, string? savedName, string name, string host, bool secure)
    {
        var server = new SignInServer(new Uri(address), savedName);

        Assert.Equal(name, server.Name);
        Assert.Equal(host, server.Address);
        Assert.Equal(secure, server.IsSecure);
    }

    [Theory]
    [InlineData("  Family Media  ", "Family Media", "F")]
    [InlineData("", "Saved name", "S")]
    [InlineData(null, "Saved name", "S")]
    public void PrefersTheBrandedNameAndUsesItsUppercasedInitial(string? brandedName, string expectedName, string initial)
    {
        var mark = new Uri("https://media.example.com/assets/mark.png");
        var server = new SignInServer(new Uri("https://media.example.com/"), "Saved name", new ServerBranding(brandedName, mark));

        Assert.Equal(expectedName, server.Name);
        Assert.Equal(initial, server.Initial);
        Assert.Equal(mark, server.MarkUrl);
    }

    [Fact]
    public async Task ReadsThePublicBrandingWithoutCredentialsAndPreservesTheServerPath()
    {
        using var server = LoopbackApiServer.InOrder("""{"server_name":"  Family Media  ","accent_color":"#123456"}""");

        var name = await SignInServer.FetchNameAsync(new Uri(server.Uri, "silo/"));

        Assert.Equal("Family Media", name);
        var request = Assert.Single(server.Requests);
        Assert.Equal("/silo/api/v2/theme/branding", request.Target);
        Assert.False(request.Headers.ContainsKey("Authorization"));
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("{\"server_name\":\" \"}")]
    [InlineData("{\"server_name\":null}")]
    [InlineData("{\"server_name\":42}")]
    [InlineData("[]")]
    [InlineData("not JSON")]
    public async Task MissingOrMalformedBrandingLeavesTheSavedNameAvailable(string json)
    {
        using var server = LoopbackApiServer.InOrder(json);

        Assert.Null(await SignInServer.FetchNameAsync(server.Uri));
        Assert.Single(server.Requests);
    }

    [Fact]
    public async Task AnUnavailableBrandingEndpointIsOptional()
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer(404, "{}"));

        Assert.Null(await SignInServer.FetchNameAsync(server.Uri));
    }

    [Fact]
    public async Task OfflineBrandingIsOptional()
    {
        Uri gone;
        using (var server = LoopbackApiServer.InOrder()) gone = server.Uri;

        Assert.Null(await SignInServer.FetchNameAsync(gone));
    }

    [Fact]
    public async Task LeavingTheScreenCancelsBranding()
    {
        using var server = LoopbackApiServer.InOrder("{}");
        using var cancellation = new CancellationTokenSource();
        cancellation.Cancel();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => SignInServer.FetchNameAsync(server.Uri, cancellation.Token));
        Assert.Empty(server.Requests);
    }
}
