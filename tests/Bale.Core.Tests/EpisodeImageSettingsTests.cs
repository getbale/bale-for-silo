using System.Net;
using Bale.Core.Connection;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

public class EpisodeImageSettingsTests
{
    private const string Supported = """{"api_version":1,"manifest_revision":17,"supports_batched_effective":true}""";

    [Theory]
    [InlineData("""{"api_version":2,"manifest_revision":17,"supports_batched_effective":true}""")]
    [InlineData("""{"api_version":1,"manifest_revision":16,"supports_batched_effective":true}""")]
    [InlineData("""{"api_version":1,"manifest_revision":17,"supports_batched_effective":false}""")]
    public async Task UnsupportedContractSkipsTheEffectiveRead(string contract)
    {
        var handler = new StubHandler().Enqueue(contract);
        using var connection = Connect(handler);
        var settings = new PlaybackSettingsFeed(connection.Api);
        Assert.Equal(EpisodeImagePreference.Unsupported, await settings.RefreshEpisodeImagesAsync());
        Assert.Equal("/silo/api/v2/settings/contract/capabilities", Assert.Single(handler.Requests).RequestUri!.AbsolutePath);
    }

    [Theory]
    [InlineData("true", EpisodeImagePreference.HideUnwatched)]
    [InlineData("false", EpisodeImagePreference.Show)]
    [InlineData("\"true\"", EpisodeImagePreference.Show)]
    public async Task ReadsTheEffectiveProfileValue(string value, EpisodeImagePreference expected)
    {
        var handler = new StubHandler().Enqueue(Supported)
            .Enqueue($$"""{"items":[{"key":"catalog.hide_unwatched_episode_images","value":{{value}}}]}""");
        using var connection = Connect(handler);
        Assert.Equal(expected, await new PlaybackSettingsFeed(connection.Api).RefreshEpisodeImagesAsync());
        Assert.Equal("/silo/api/v2/settings/values/effective?keys=catalog.hide_unwatched_episode_images",
            handler.Requests[1].RequestUri!.PathAndQuery);
    }

    [Fact]
    public async Task KeepsConfirmedValueOnFailureAndClearsItOnProfileChange()
    {
        var handler = new StubHandler().Enqueue(Supported)
            .Enqueue("""{"items":[{"key":"catalog.hide_unwatched_episode_images","value":true}]}""")
            .Enqueue(HttpStatusCode.Forbidden, "{}")
            .Enqueue(HttpStatusCode.Forbidden, "{}")
            .Enqueue(Supported).Enqueue(HttpStatusCode.NotFound, "{}");
        using var connection = Connect(handler);
        var settings = new PlaybackSettingsFeed(connection.Api);
        Assert.Equal(EpisodeImagePreference.HideUnwatched, await settings.RefreshEpisodeImagesAsync());
        Assert.Equal(EpisodeImagePreference.HideUnwatched, await settings.RefreshEpisodeImagesAsync());
        settings.Reset();
        Assert.Equal(EpisodeImagePreference.Unknown, await settings.RefreshEpisodeImagesAsync());
        Assert.Equal(EpisodeImagePreference.Unsupported, await settings.RefreshEpisodeImagesAsync());
    }

    private static SiloConnection Connect(StubHandler handler) =>
        new(new Uri("https://example.com/silo/"), new ClientIdentity("d", "x", "xbox", "Bale"), transport: handler);
}
