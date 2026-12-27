using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.GridFeedTests;
using static Bale.Core.Tests.SettingsTestSupport;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

// The feed's calls in Rust (native/bale-core/src/settings_calls.rs) against today's C#: one server answers both, and
// requests, results, failures and the values kept afterwards must be the same.
public sealed partial class SubtitleSettingsFeedTests
{
    private static readonly string[] Keys =
        [SubtitleSettingsFeed.LanguageKey, SubtitleSettingsFeed.ModeKey, SubtitleSettingsFeed.ShowForcedKey, SubtitleSettingsFeed.AppearanceKey];

    private static readonly string[] Values =
    [
        "\"pt-BR\"", "\" pt-BR \"", "\"en_US\"", "\"eng-Latn-US\"", "\"en\\n\"", "\"Off\"", "\"default\"", "\"und\"", "\"UND\"", "\"und-US\"", "\"e\"", "\"english\"",
        "\"en--US\"", "\"en-\"", "\"\u00e9n\"", "\"en-123456789\"", "\"\"", "\" \"", "\"off\"", "\"auto\"", "\" OFF \"", "\"ALWAYS\\u00a0\"", "\"always\"", "\"forced_only\"",
        "true", "false", "\"true\"", "\" False\"", "0", "1", "12.5", "null", "[]", "[\"en\"]", "{}", "{\"fontSize\":\"small\"}",
        "{\"fontSize\":\"small\",\"fontSize\":null}", "{\"position\":\"top\",\"textOpacity\":\"40\",\"textOutline\":\"TRUE\",\"fontColor\":\"#FACC15\"}",
    ];

    /// <summary>One server, asked by today's feed and by the feed that calls Rust.</summary>
    internal sealed class Both : IDisposable
    {
        private readonly LoopbackApiServer _server;
        private readonly SiloClient _old;
        private readonly SiloClient _client;
        private readonly SubtitleSettingsFeedReference _today;

        public Both(Answer answer)
        {
            _server = new LoopbackApiServer(request => answer(request));
            _old = SignedIn(_server);
            _client = SignedIn(_server);
            _today = new SubtitleSettingsFeedReference(GeneratedClient.Of(_old));
        }

        public async Task SameAsync<T>(Func<SubtitleSettingsFeedReference, Task<T>> today, Func<SubtitleSettingsFeed, Task<T>> now)
        {
            T? expected = default, actual = default;
            var start = _server.Requests.Length;
            var expectedError = await Record.ExceptionAsync(async () => expected = await today(_today));
            var middle = _server.Requests.Length;
            var error = await Record.ExceptionAsync(async () => actual = await now(_client.SubtitleSettings));
            var asked = _server.Requests;
            AssertSameRequests(asked[start..middle], asked[middle..]);
            AssertSameError(expectedError, error);
            Assert.Equal(expected, actual);
            var feed = _client.SubtitleSettings;
            Assert.Equal((_today.Preferences, _today.Appearance), (feed.Preferences, feed.Appearance));
        }

        /// <summary>The members of an appearance go out in another order, which says nothing in JSON.</summary>
        private static void AssertSameRequests(LoopbackApiRequest[] expected, LoopbackApiRequest[] actual)
        {
            Assert.Equal(expected.Select(request => (request.Method, request.Target)), actual.Select(request => (request.Method, request.Target)));
            foreach (var (one, other) in expected.Zip(actual))
                Assert.True(one.Body == other.Body || JsonNode.DeepEquals(JsonNode.Parse(one.Body), JsonNode.Parse(other.Body)), $"{one.Body} is not {other.Body}");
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
        var rng = new Random(90_000 + seed);
        var answer = "";
        using var both = new Both(_ => (200, answer));
        for (var round = 0; round < 300; round++)
        {
            answer = OddValues(rng, Keys, Values);
            await both.SameAsync(feed => feed.RefreshAsync(), feed => feed.RefreshAsync());
        }
    }

    [Fact]
    public async Task APageOfAProxyChangesNothing()
    {
        using var server = InOrder("<html>");
        using var api = Connect(server);
        var feed = new SubtitleSettingsFeed(api);
        await Assert.ThrowsAnyAsync<JsonException>(() => feed.RefreshAsync());
        Assert.Equal((new SubtitlePreferences(), new SubtitleAppearanceSetting(SubtitleAppearance.Default)), (feed.Preferences, feed.Appearance));
    }

    [Fact]
    public async Task WhatWasAskedForTheProfileBeforeIsDropped()
    {
        var release = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = LoopbackApiServer.Of(async request =>
        {
            await release.Task;
            return new(200, Effective);
        });
        using var api = Connect(server);
        var feed = new SubtitleSettingsFeed(api);
        var asked = feed.RefreshAsync();
        await AllAskedAsync(server, 1);
        api.ForgetSettings();
        release.SetResult();
        await asked;
        Assert.Equal((new SubtitlePreferences(), new SubtitleAppearanceSetting(SubtitleAppearance.Default)), (feed.Preferences, feed.Appearance));
    }
}
