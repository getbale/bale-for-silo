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
            Assert.Equal(_today.LanguageSuggestions, feed.LanguageSuggestions);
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

    [Theory]
    [InlineData(200, """{"key":"k","value":{"a":1},"scope":"profile","revision":4}""")]
    [InlineData(200, "null")]
    [InlineData(204, "")]
    [InlineData(404, """{"title":"Not found","detail":"unknown setting key"}""")]
    [InlineData(403, """{"title":"Forbidden"}""")]
    [InlineData(422, "")]
    [InlineData(500, """{"title":"Down"}""")]
    public async Task EveryChangeIsTheSame(int status, string json)
    {
        // Before and after revision 14, with an appearance of the profile's and of this device.
        foreach (var (scope, revision) in new[] { ("profile", 30), ("profile_device", 30), ("profile", 13), ("profile_device", 13) })
        {
            using var both = new Both(request => request.Method == "GET" ? (200, $$"""
                {"items":[{"key":"playback.subtitle_language","value":"ja","scope":"profile","suggested_values":["en"]},{"key":"playback.subtitle_mode","value":"always"},
                {"key":"playback.show_forced_subtitles","value":false},
                {"key":"playback.subtitle_appearance","value":{"fontSize":"small","textOpacity":40},"scope":"{{scope}}"}],"revision":{{revision}}}
                """) : (status, json));
            await EveryChangeAsync(both);
            await both.SameAsync(feed => feed.RefreshAsync(), feed => feed.RefreshAsync());
            await EveryChangeAsync(both);
        }
    }

    [Theory]
    [InlineData(404, """{"title":"Not found","detail":"unknown setting key"}""")]
    [InlineData(403, "")]
    [InlineData(500, """{"title":"Down"}""")]
    [InlineData(200, "<html>")]
    public async Task AChangeWhoseReadFailsIsTheSame(int status, string json)
    {
        using var both = new Both(request => request.Method == "GET" ? (status, json) : (204, ""));
        await EveryChangeAsync(both);
    }

    private static async Task EveryChangeAsync(Both both)
    {
        foreach (var tag in new[] { "fr", " pt-BR ", "", "  ", "e\u0301/\"" })
            await both.SameAsync(feed => feed.SetLanguageAsync(tag), feed => feed.SetLanguageAsync(tag));
        foreach (var mode in SubtitleModes.All)
            await both.SameAsync(feed => feed.SetModeAsync(mode), feed => feed.SetModeAsync(mode));
        foreach (var on in new[] { true, false })
            await both.SameAsync(feed => feed.SetShowForcedAsync(on), feed => feed.SetShowForcedAsync(on));

        var odd = new SubtitleAppearance(SubtitleFontSize.XXLarge, "\u30d2\u30e9\u30ae\u30ce \u89d2\u30b4", "white", 0, "#ABCDEF", SubtitleBackgroundStyle.None, 140, true, "#14532d",
            SubtitlePosition.LowerThird);
        foreach (var on in new[] { false, true, true, false })
        {
            await both.SameAsync(feed => feed.SetAppearanceAsync(odd), feed => feed.SetAppearanceAsync(odd));
            await both.SameAsync(feed => feed.SetAppearanceOnlyOnThisDeviceAsync(on), feed => feed.SetAppearanceOnlyOnThisDeviceAsync(on));
            await both.SameAsync(feed => feed.SetAppearanceAsync(SubtitleAppearance.Default), feed => feed.SetAppearanceAsync(SubtitleAppearance.Default));
        }
    }

    [Fact]
    public async Task APageOfAProxyChangesNothing()
    {
        using var server = InOrder("<html>", "<html>", "<html>");
        using var api = Connect(server);
        var feed = new SubtitleSettingsFeed(api);
        await Assert.ThrowsAnyAsync<JsonException>(() => feed.RefreshAsync());
        await Assert.ThrowsAnyAsync<JsonException>(() => feed.SetModeAsync(SubtitleMode.Off));
        await Assert.ThrowsAnyAsync<JsonException>(() => feed.SetAppearanceAsync(SubtitleAppearance.Default with { FontSize = SubtitleFontSize.Small }));
        Assert.Equal((new SubtitlePreferences(), new SubtitleAppearanceSetting(SubtitleAppearance.Default)), (feed.Preferences, feed.Appearance));
    }

    [Fact]
    public async Task WhatWasAskedForTheProfileBeforeIsDropped()
    {
        var release = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = LoopbackApiServer.Of(async request =>
        {
            await release.Task;
            return request.Method == "GET" ? new(200, Effective) : new LoopbackApiAnswer(204, "");
        });
        using var api = Connect(server);
        var feed = new SubtitleSettingsFeed(api);
        var asked = Task.WhenAll(feed.RefreshAsync(), feed.SetAppearanceAsync(SubtitleAppearance.Default with { FontSize = SubtitleFontSize.Small }));
        await AllAskedAsync(server, 2);
        api.ForgetSettings();
        release.SetResult();
        await asked;
        Assert.Equal((new SubtitlePreferences(), new SubtitleAppearanceSetting(SubtitleAppearance.Default)), (feed.Preferences, feed.Appearance));
        Assert.Empty(feed.LanguageSuggestions);
    }
}
