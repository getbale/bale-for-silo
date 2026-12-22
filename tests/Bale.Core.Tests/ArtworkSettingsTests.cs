using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>What C# keeps of the artwork settings; artwork_settings.rs tests how they are read.</summary>
public class ArtworkSettingsTests
{
    private const string Contract = """{"api_version":1,"manifest_revision":17,"supports_batched_effective":true}""";

    [Theory]
    [InlineData("false", "true", false, EpisodeImagePreference.HideUnwatched)]
    [InlineData("true", "false", true, EpisodeImagePreference.Show)]
    [InlineData("null", "\"true\"", true, EpisodeImagePreference.Show)]
    public async Task BothSettingsTakeOneRead(string titleArt, string hide, bool expectedTitleArt, EpisodeImagePreference expectedImages)
    {
        using var server = new SettingsServer(() => (200, Values(titleArt, hide)));
        var settings = server.Feed();
        var (title, images) = (settings.RefreshTitleArtAsync(), settings.RefreshEpisodeImagesAsync());
        Assert.Equal(expectedTitleArt, await title);
        Assert.Equal(expectedImages, await images);
        Assert.Equal(1, server.Reads);
    }

    [Fact]
    public async Task AFailedReadKeepsTheLastAnswerUntilTheProfileChanges()
    {
        var answer = (200, Values("false", "true"));
        using var server = new SettingsServer(() => answer);
        var settings = server.Feed();
        Assert.False(await settings.RefreshTitleArtAsync());
        answer = (403, "{}");
        Assert.False(await settings.RefreshTitleArtAsync());
        Assert.Equal(EpisodeImagePreference.HideUnwatched, await settings.RefreshEpisodeImagesAsync());
        settings.Reset();
        Assert.True(await settings.RefreshTitleArtAsync());
        Assert.Equal(EpisodeImagePreference.Unknown, await settings.RefreshEpisodeImagesAsync());
        answer = (404, "{}");
        Assert.True(await settings.RefreshTitleArtAsync());
        Assert.Equal(EpisodeImagePreference.Unsupported, await settings.RefreshEpisodeImagesAsync());
    }

    [Fact]
    public async Task TheDeviceRemembersThemPerProfile()
    {
        var answer = (200, Values("false", "true"));
        using var server = new SettingsServer(() => answer);
        var (memory, profile) = (new Memory(), "one");
        Assert.False(await server.Feed(() => profile, memory).RefreshTitleArtAsync());
        Assert.Equal(new[] { "False", "hide" }, memory.Values.Values);

        // The next start can't reach the server.
        answer = (500, "{}");
        var next = server.Feed(() => profile, memory);
        Assert.False(await next.RefreshTitleArtAsync());
        Assert.Equal(EpisodeImagePreference.HideUnwatched, await next.RefreshEpisodeImagesAsync());
        profile = "two";
        next.Reset();
        Assert.True(await next.RefreshTitleArtAsync());
        Assert.Equal(EpisodeImagePreference.Unknown, await next.RefreshEpisodeImagesAsync());
        Assert.Equal(2, memory.Values.Count);
    }

    [Fact]
    public async Task AReadOfThePreviousProfileChangesNothing()
    {
        var release = new ManualResetEventSlim();
        using var server = new SettingsServer(() =>
        {
            release.Wait(TimeSpan.FromSeconds(10));
            return (200, Values("false", "true"));
        });
        var memory = new Memory();
        var settings = server.Feed(() => "one", memory);
        var read = settings.RefreshEpisodeImagesAsync();
        settings.Reset();
        release.Set();
        Assert.Equal(EpisodeImagePreference.Unknown, await read);
        Assert.Empty(memory.Values);
        Assert.Equal(EpisodeImagePreference.HideUnwatched, await settings.RefreshEpisodeImagesAsync());
    }

    private static string Values(string titleArt, string hide) =>
        $$"""{"items":[{"key":"ui.title_art","value":{{titleArt}}},{"key":"catalog.hide_unwatched_episode_images","value":{{hide}}}]}""";

    /// <summary>Knows both settings; <paramref name="values"/> answers each read of them.</summary>
    private sealed class SettingsServer : IDisposable
    {
        private readonly LoopbackApiServer _server;
        private readonly BaleCoreApi _api;
        private readonly SiloConnection _connection;

        public SettingsServer(Func<(int, string)> values)
        {
            _server = new LoopbackApiServer(request =>
                request.Path.EndsWith("/capabilities", StringComparison.Ordinal) ? (200, Contract) : values());
            _api = new BaleCoreApi(ServerAddress.ToBaseUrl(_server.Uri),
                (_, _) => Task.FromResult<IReadOnlyList<KeyValuePair<string, string>>>(Array.Empty<KeyValuePair<string, string>>()));
            _connection = new SiloConnection(_server.Uri, new ClientIdentity("d", "x", "xbox", "Bale"));
        }

        public int Reads => _server.Requests.Count(request => request.Path.EndsWith("/effective", StringComparison.Ordinal));

        public PlaybackSettingsFeed Feed(Func<string?>? scope = null, ISettingsMemory? memory = null) =>
            new(_connection.Api, scope) { Native = _api, Memory = memory };

        public void Dispose()
        {
            _connection.Dispose();
            _api.Dispose();
            _server.Dispose();
        }
    }

    private sealed class Memory : ISettingsMemory
    {
        public Dictionary<string, string> Values { get; } = new();
        public string? Read(string key) => Values.GetValueOrDefault(key);
        public void Write(string key, string value) => Values[key] = value;
    }
}
