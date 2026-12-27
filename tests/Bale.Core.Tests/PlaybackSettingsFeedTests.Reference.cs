using System.Text.Json;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.GridFeedTests;
using static Bale.Core.Tests.SettingsTestSupport;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

// The feed's calls in Rust (native/bale-core/src/settings_calls.rs) against today's C#: one server answers both, and
// requests, results, failures and the values kept afterwards must be the same.
public sealed partial class PlaybackSettingsFeedTests
{
    private static readonly string[] Keys = [PlaybackSettingsFeed.AutoPlayNextKey, PlaybackSettingsFeed.NextUpPromptSecondsKey,
        PlaybackSettingsFeed.IntroSkipModeKey, PlaybackSettingsFeed.AutoSkipCreditsKey, PlaybackSettingsFeed.AudioLanguageKey,
        PlaybackSettingsFeed.BufferingQualityModeKey, PlaybackSettingsFeed.NextUpEnabledKey];

    private static readonly string[] Values =
    [
        "true", "false", "\"true\"", "\" FALSE \"", "\"yes\"", "0", "1", "10", "10.0", "1e2", "1.2e1", "12.5", "-5", "300", "9999999999", "1e28", "-1e28",
        "1e300", "\"45\"", "\" 45 \"", "\"45.0\"", "\"1e2\"", "\"never\"", "\"never\"", "\"ask\"", "\"ask\"", "\"always\"", "\"always\"", "\"Always\"",
        "\" ask \"", "\"\"", "\"es\"", "\" pt-BR \"", "\"x-silo-original\"", "null", "{}", "[]", "[true]", "{\"value\":true}",
    ];

    /// <summary>One server, asked by today's feed and by the feed that calls Rust.</summary>
    private sealed class Both : IDisposable
    {
        private readonly LoopbackApiServer _server;
        private readonly SiloClient _old;
        private readonly SiloClient _client;
        private readonly PlaybackSettingsFeedReference _today;

        public Both(Answer answer)
        {
            _server = new LoopbackApiServer(request => answer(request));
            _old = SignedIn(_server);
            _client = SignedIn(_server);
            _today = new PlaybackSettingsFeedReference(GeneratedClient.Of(_old));
        }

        public async Task SameAsync<T>(Func<PlaybackSettingsFeedReference, Task<T>> today, Func<PlaybackSettingsFeed, Task<T>> now)
        {
            await SameCallAsync(_server, _old, _client, _ => today(_today), client => now(client.Settings));
            var feed = _client.Settings;
            Assert.Equal((_today.AutoPlayNext, _today.NextUpPromptSeconds, _today.IntroSkip, _today.AutoSkipCredits, _today.BufferingQuality,
                    _today.NextEpisode, _today.AudioLanguage),
                (feed.AutoPlayNext, feed.NextUpPromptSeconds, feed.IntroSkip, feed.AutoSkipCredits, feed.BufferingQuality,
                    feed.NextEpisode, feed.AudioLanguage));
        }

        public void Dispose()
        {
            _old.Dispose();
            _client.Dispose();
            _server.Dispose();
        }
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(3)]
    public async Task OddAnswersAreReadTheSame(int seed)
    {
        var rng = new Random(80_000 + seed);
        var answer = "";
        using var both = new Both(_ => (200, answer));
        for (var round = 0; round < 300; round++)
        {
            answer = OddValues(rng, Keys, Values);
            await both.SameAsync(feed => feed.RefreshAsync(), feed => feed.RefreshAsync());
        }
    }

    [Fact]
    public async Task ARejectedLoginIsRenewedTheSame()
    {
        using var both = new Both(request => request.Path == "/api/v2/auth/refresh"
            ? (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""")
            : request.Bearer != "new" ? (401, """{"title":"Unauthorized"}""")
            : request.Method == "GET" ? (200, """{"items":[{"key":"playback.auto_play_next","value":false}]}""") : (204, ""));
        await both.SameAsync(feed => feed.RefreshAsync(), feed => feed.RefreshAsync());
    }

    [Fact]
    public async Task APageOfAProxyChangesNothing()
    {
        using var server = InOrder("<html>");
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        await Assert.ThrowsAnyAsync<JsonException>(() => feed.RefreshAsync());
        Assert.Equal(new BooleanSetting(true), feed.AutoPlayNext);
    }

    [Fact]
    public async Task WhatWasAskedForTheProfileBeforeIsDropped()
    {
        var release = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = LoopbackApiServer.Of(async request =>
        {
            await release.Task;
            return new LoopbackApiAnswer(200, """
                {"items":[{"key":"playback.auto_play_next","value":false},{"key":"playback.next_up_prompt_seconds","value":60},
                {"key":"playback.intro_skip_mode","value":"always"},{"key":"playback.auto_skip_credits","value":true},
                {"key":"playback.buffering_quality_mode","value":"never"}]}
                """);
        });
        using var api = Connect(server);
        var memory = new FakeSettingsMemory();
        var feed = new PlaybackSettingsFeed(api, () => "server\nprofile") { Memory = memory };
        var read = feed.RefreshAsync();
        await AllAskedAsync(server, 1);
        feed.Reset();
        release.SetResult();
        await read;
        Assert.Equal((new BooleanSetting(true), new IntegerSetting(30), new IntroSkipSetting(), new BooleanSetting(false), new BufferingQualitySetting()),
            (feed.AutoPlayNext, feed.NextUpPromptSeconds, feed.IntroSkip, feed.AutoSkipCredits, feed.BufferingQuality));
        Assert.Empty(memory.Values);
    }
}
