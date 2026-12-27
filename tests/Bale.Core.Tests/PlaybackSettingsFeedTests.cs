using Bale.Core.Settings;
using static Bale.Core.Tests.SettingsTestSupport;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

public sealed partial class PlaybackSettingsFeedTests
{
    [Fact]
    public async Task DefaultsOnAndReadsTheEffectiveValueAndScope()
    {
        using var server = InOrder(
            (200, """{"items":[{"key":"playback.auto_play_next","value":false,"scope":"profile_device","source":"stored"}],"revision":3}"""),
            (200, """{"items":[{"key":"playback.auto_play_next","value":false,"scope":"profile","source":"stored"}],"revision":3}"""),
            (200, """{"items":[],"revision":3}"""));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new BooleanSetting(true), feed.AutoPlayNext);
        Assert.Equal(new BooleanSetting(false, true, true), await feed.RefreshAsync());
        Assert.Equal(new BooleanSetting(false, false, true), await feed.RefreshAsync());
        Assert.Equal(new BooleanSetting(true, false, true), await feed.RefreshAsync());
        Assert.Equal("/silo/api/v2/settings/values/effective", server.Requests[0].Path);
        Assert.Contains("keys=playback.auto_play_next", server.Requests[0].Parameters);
    }

    [Fact]
    public async Task ReadsTheShowNextUpLeadWithAutoPlay()
    {
        // playback.next_up_prompt_seconds: integer 0–120, default 30 (settings manifest; Android e580e1811).
        using var server = InOrder(
            (200, """{"items":[{"key":"playback.next_up_prompt_seconds","value":10,"scope":"profile_device","source":"stored"}],"revision":3}"""),
            (200, """{"items":[{"key":"playback.next_up_prompt_seconds","value":0,"scope":"profile","source":"stored"}],"revision":4}"""),
            (200, """{"items":[{"key":"playback.next_up_prompt_seconds","value":300,"scope":"profile"}],"revision":5}"""),
            (200, """{"items":[{"key":"playback.next_up_prompt_seconds","value":"45","scope":"profile"}],"revision":6}"""),
            (200, """{"items":[{"key":"playback.next_up_prompt_seconds","value":12.5,"scope":"profile"}],"revision":7}"""),
            (200, """{"items":[],"revision":8}"""),
            (200, """{"items":[{"key":"playback.next_up_prompt_seconds","value":60,"scope":"profile"}],"revision":9}"""),
            (500, """{"detail":"No"}"""));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new IntegerSetting(30), feed.NextUpPromptSeconds);
        await feed.RefreshAsync();
        Assert.Equal(new IntegerSetting(10, true, true), feed.NextUpPromptSeconds);
        Assert.Contains("keys=playback.next_up_prompt_seconds", server.Requests[0].Parameters);
        await feed.RefreshAsync();
        Assert.Equal(new IntegerSetting(0, false, true), feed.NextUpPromptSeconds);
        await feed.RefreshAsync();
        Assert.Equal(new IntegerSetting(120, false, true), feed.NextUpPromptSeconds);
        await feed.RefreshAsync();
        Assert.Equal(new IntegerSetting(45, false, true), feed.NextUpPromptSeconds);
        await feed.RefreshAsync();
        Assert.Equal(new IntegerSetting(30, false, true), feed.NextUpPromptSeconds);
        await feed.RefreshAsync();
        Assert.Equal(new IntegerSetting(30, false, true), feed.NextUpPromptSeconds);
        // A failed read keeps the last value; Reset (a profile switch) drops it.
        await feed.RefreshAsync();
        await Assert.ThrowsAnyAsync<Exception>(() => feed.RefreshAsync());
        Assert.Equal(new IntegerSetting(60, false, true), feed.NextUpPromptSeconds);
        feed.Reset();
        Assert.Equal(new IntegerSetting(30), feed.NextUpPromptSeconds);
    }

    [Fact]
    public async Task ReadsSkipIntrosAndSkipCreditsWithAutoPlay()
    {
        // playback.intro_skip_mode: never/ask/always, default ask; playback.auto_skip_credits: boolean, default off
        // (settings manifest; TvSettingsScreen.kt:1403, :1408).
        using var server = InOrder(
            (200, """
                {"items":[{"key":"playback.intro_skip_mode","value":"always","scope":"profile_device","source":"stored"},
                {"key":"playback.auto_skip_credits","value":true,"scope":"profile","source":"stored"}],"revision":30}
                """),
            (200, """
                {"items":[{"key":"playback.intro_skip_mode","value":"never","scope":"profile"},
                {"key":"playback.auto_skip_credits","value":true,"scope":"profile_device"}],"revision":30}
                """),
            (200, """{"items":[{"key":"playback.intro_skip_mode","value":"sometimes","scope":"profile"}],"revision":30}"""),
            (200, """{"items":[],"revision":30}"""));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new IntroSkipSetting(IntroSkipMode.Ask), feed.IntroSkip);
        Assert.Equal(new BooleanSetting(false), feed.AutoSkipCredits);
        await feed.RefreshAsync();
        Assert.Equal(new IntroSkipSetting(IntroSkipMode.Always, true, true), feed.IntroSkip);
        Assert.Equal(new BooleanSetting(true, false, true), feed.AutoSkipCredits);
        var query = server.Requests[0].Parameters;
        Assert.Contains("keys=playback.intro_skip_mode", query);
        Assert.Contains("keys=playback.auto_skip_credits", query);
        await feed.RefreshAsync();
        Assert.Equal(new IntroSkipSetting(IntroSkipMode.Never, false, true), feed.IntroSkip);
        Assert.Equal(new BooleanSetting(true, true, true), feed.AutoSkipCredits);
        // A mode Bale does not know is the contract default; a key the server leaves out is its default too.
        await feed.RefreshAsync();
        Assert.Equal(new IntroSkipSetting(IntroSkipMode.Ask, false, true), feed.IntroSkip);
        Assert.Equal(new BooleanSetting(false, false, true), feed.AutoSkipCredits);
        await feed.RefreshAsync();
        Assert.Equal(new IntroSkipSetting(IntroSkipMode.Ask, false, true), feed.IntroSkip);
        feed.Reset();
        Assert.Equal(new IntroSkipSetting(), feed.IntroSkip);
        Assert.Equal(new BooleanSetting(false), feed.AutoSkipCredits);
    }

    private const string Stored = """{"key":"k","value":true,"scope":"profile_device","revision":4}""";

    private static string NextEpisodeRows(bool enabled, bool autoPlay, string enabledScope = "profile", string autoPlayScope = "profile") => $$"""
        {"items":[{"key":"playback.auto_play_next","value":{{(autoPlay ? "true" : "false")}},"scope":"{{autoPlayScope}}"},
        {"key":"playback.next_up_enabled","value":{{(enabled ? "true" : "false")}},"scope":"{{enabledScope}}"}],"revision":33}
        """;

    [Theory]
    [InlineData(true, true, NextEpisodeMode.AutoPlay)]
    [InlineData(true, false, NextEpisodeMode.Ask)]
    [InlineData(false, true, NextEpisodeMode.Off)]
    [InlineData(false, false, NextEpisodeMode.Off)]
    public async Task NextEpisodeIsOneChoiceForBothSettings(bool enabled, bool autoPlay, NextEpisodeMode mode)
    {
        using var server = InOrder((200, NextEpisodeRows(enabled, autoPlay)), (200, NextEpisodeRows(enabled, autoPlay, "profile_device")));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new NextEpisodeSetting(), feed.NextEpisode);
        await feed.RefreshAsync();
        Assert.Equal(new NextEpisodeSetting(mode, false, true), feed.NextEpisode);
        await feed.RefreshAsync();
        Assert.Equal(new NextEpisodeSetting(mode, true, true), feed.NextEpisode);
        feed.Reset();
        Assert.Equal(new NextEpisodeSetting(), feed.NextEpisode);
    }

    private static string[] Changes(LoopbackApiServer server) => server.Requests.Where(request => request.Method != "GET")
        .Select(request => $"{request.Method} {request.Path[(request.Path.LastIndexOf('.') + 1)..]} {request.Body}".TrimEnd()).ToArray();

    [Theory]
    [InlineData(NextEpisodeMode.Off, "PUT next_up_enabled {\"value\":false}", "PUT auto_play_next {\"value\":false}")]
    [InlineData(NextEpisodeMode.Ask, "PUT auto_play_next {\"value\":false}", "PUT next_up_enabled {\"value\":true}")]
    [InlineData(NextEpisodeMode.AutoPlay, "PUT auto_play_next {\"value\":true}", "PUT next_up_enabled {\"value\":true}")]
    public async Task ANextEpisodeChoiceIsStoredForThisDevice(NextEpisodeMode mode, params string[] changes)
    {
        using var server = InOrder((200, NextEpisodeRows(true, true)), (200, Stored), (200, Stored));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        await feed.RefreshAsync();
        Assert.Equal(new NextEpisodeSetting(mode, true, true), await feed.SetNextEpisodeAsync(mode));
        Assert.Equal(changes, Changes(server));
        Assert.All(server.Requests.Skip(1), request => Assert.Contains("scope=profile_device", request.Parameters));
    }

    [Fact]
    public async Task AServerWithoutOffGetsOnlyTheAutoPlayChoice()
    {
        using var server = InOrder((422, "{}"), (200, """{"items":[],"revision":30}"""), (200, Stored));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        await feed.RefreshAsync();
        Assert.Equal(new NextEpisodeSetting(NextEpisodeMode.AutoPlay), feed.NextEpisode);
        Assert.True(feed.BufferingQuality.Supported);
        Assert.Equal(new NextEpisodeSetting(NextEpisodeMode.AutoPlay), await feed.SetNextEpisodeAsync(NextEpisodeMode.Off));
        Assert.Equal(new NextEpisodeSetting(NextEpisodeMode.Ask, true), await feed.SetNextEpisodeAsync(NextEpisodeMode.Ask));
        Assert.Equal(["PUT auto_play_next {\"value\":false}"], Changes(server));
    }

    [Theory]
    [InlineData(NextEpisodeMode.AutoPlay, 0, NextEpisodeMode.Off)]
    [InlineData(NextEpisodeMode.AutoPlay, 1, NextEpisodeMode.Off)]
    [InlineData(NextEpisodeMode.Ask, 1, NextEpisodeMode.Off)]
    public async Task AFailedChoiceLeavesOffAsItWas(NextEpisodeMode mode, int stored, NextEpisodeMode left)
    {
        (int, string)[] answers = [(200, NextEpisodeRows(false, false)), .. Enumerable.Repeat((200, Stored), stored), (500, "{}")];
        using var server = InOrder(answers);
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        await feed.RefreshAsync();
        await Assert.ThrowsAnyAsync<Exception>(() => feed.SetNextEpisodeAsync(mode));
        Assert.Equal(left, feed.NextEpisode.Mode);
    }

    [Fact]
    public async Task ReadsTheAudioLanguageAndWhoSetIt()
    {
        static string Row(string value, string scope) =>
            $$"""{"items":[{"key":"playback.audio_language","value":{{value}},"scope":"{{scope}}"}],"revision":35}""";
        using var server = InOrder((200, Row("\"en\"", "profile")), (200, Row("\"x-silo-original\"", "profile_device")),
            (200, Row("null", "default")));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new AudioLanguageSetting(), feed.AudioLanguage);
        await feed.RefreshAsync();
        Assert.Equal(new AudioLanguageSetting("en", false, true), feed.AudioLanguage);
        // The original language of each title is a value of its own to store, and no language to look for.
        await feed.RefreshAsync();
        Assert.Equal(new AudioLanguageSetting("", true, true), feed.AudioLanguage);
        await feed.RefreshAsync();
        Assert.Equal(new AudioLanguageSetting("", false, true), feed.AudioLanguage);
        feed.Reset();
        Assert.Equal(new AudioLanguageSetting(), feed.AudioLanguage);
    }

    [Fact]
    public void IntroSkipModesRoundTripTheirWireValues()
    {
        Assert.Equal(["never", "ask", "always"], Enum.GetValues<IntroSkipMode>().Select(IntroSkipModes.Wire));
        foreach (var mode in Enum.GetValues<IntroSkipMode>()) Assert.Equal(mode, IntroSkipModes.FromWire(IntroSkipModes.Wire(mode)));
        Assert.Null(IntroSkipModes.FromWire("countdown"));
        Assert.Null(IntroSkipModes.FromWire(null));
        Assert.Equal(IntroSkipMode.Ask, IntroSkipModes.Default);
        Assert.Equal("playback.intro_skip_mode", IntroSkipModes.Key);
    }

    [Fact]
    public async Task AFailedReadKeepsTheLastValueAndResetDropsIt()
    {
        using var server = InOrder(
            (200, """{"items":[{"key":"playback.auto_play_next","value":false,"scope":"profile"}],"revision":1}"""),
            (500, """{"detail":"No"}"""));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        await feed.RefreshAsync();
        await Assert.ThrowsAnyAsync<Exception>(() => feed.RefreshAsync());
        Assert.False(feed.AutoPlayNext.Value);
        feed.Reset();
        Assert.Equal(new BooleanSetting(true), feed.AutoPlayNext);
    }
}

public class BufferingQualitySettingTests
{
    [Fact]
    public async Task ReadsTheModeWithAutoPlayAndItsScope()
    {
        using var server = InOrder(
            (200, """
                {"items":[{"key":"playback.auto_play_next","value":true,"scope":"profile","source":"stored"},
                {"key":"playback.buffering_quality_mode","value":"never","scope":"profile_device","source":"stored"}],"revision":30}
                """),
            (200, """
                {"items":[{"key":"playback.auto_play_next","value":true,"scope":"default","source":"default"},
                {"key":"playback.buffering_quality_mode","value":"always","scope":"default","source":"default"}],"revision":30}
                """));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new BufferingQualitySetting(BufferingQualityMode.Always), feed.BufferingQuality);
        await feed.RefreshAsync();
        Assert.Equal(new BufferingQualitySetting(BufferingQualityMode.Never, true, true), feed.BufferingQuality);
        await feed.RefreshAsync();
        Assert.Equal(new BufferingQualitySetting(BufferingQualityMode.Always, false, true), feed.BufferingQuality);
        var query = server.Requests[0].Parameters;
        Assert.Contains("keys=playback.auto_play_next", query);
        Assert.Contains("keys=playback.buffering_quality_mode", query);
    }

    [Fact]
    public async Task TheLastModeSeenOnThisDeviceStandsInUntilTheFirstRead()
    {
        using var server = InOrder(
            (200, """{"items":[{"key":"playback.buffering_quality_mode","value":"ask","scope":"profile"}],"revision":3}"""),
            (200, """{"items":[{"key":"playback.buffering_quality_mode","value":"never","scope":"profile"}],"revision":4}"""));
        using var api = Connect(server);
        var memory = new FakeSettingsMemory();
        var profile = "p1";
        var feed = new PlaybackSettingsFeed(api, () => "server\n" + profile) { Memory = memory };
        Assert.Equal(BufferingQualityMode.Always, feed.BufferingQuality.Value);
        await feed.RefreshAsync();
        Assert.Equal(BufferingQualityMode.Ask, feed.BufferingQuality.Value);
        var key = Assert.Single(memory.Values).Key;
        Assert.DoesNotContain("server", key);
        // A new launch (or a reset) for the same profile starts on the remembered mode until its own read.
        var next = new PlaybackSettingsFeed(api, () => "server\n" + profile) { Memory = memory };
        Assert.Equal(BufferingQualityMode.Ask, next.BufferingQuality.Value);
        await next.RefreshAsync();
        Assert.Equal(BufferingQualityMode.Never, next.BufferingQuality.Value);
        next.Reset();
        Assert.Equal(BufferingQualityMode.Never, next.BufferingQuality.Value);
        // Another profile has its own memory; no profile, no memory.
        profile = "p2";
        Assert.Equal(BufferingQualityMode.Always, next.BufferingQuality.Value);
        Assert.Equal(BufferingQualityMode.Always,
            new PlaybackSettingsFeed(api, () => null) { Memory = memory }.BufferingQuality.Value);
    }

    [Fact]
    public async Task ThePlayerFollowsTheModeThatIsKnown()
    {
        using var server = InOrder((200, """{"items":[{"key":"playback.buffering_quality_mode","value":"ask","scope":"profile"}],"revision":30}"""));
        using var client = GridFeedTests.SignedIn(server);
        Assert.Equal(BufferingQualityMode.Always, client.Playback.BufferingQualityMode());
        await client.Settings.RefreshAsync();
        Assert.Equal(BufferingQualityMode.Ask, client.Playback.BufferingQualityMode());
    }

    [Fact]
    public async Task WhatIsKnownIsTheSameObjectUntilItChangesAndStaysAfterTheClientIsGone()
    {
        var row = """{"items":[{"key":"playback.audio_language","value":"ja","scope":"profile"}],"revision":30}""";
        using var server = InOrder((200, row), (200, row));
        var client = GridFeedTests.SignedIn(server);
        var feed = client.Settings;
        await feed.RefreshAsync();
        var known = feed.AudioLanguage;
        await feed.RefreshAsync();
        Assert.Same(known, feed.AudioLanguage);
        client.Dispose();
        Assert.Same(known, feed.AudioLanguage);
    }

    [Theory]
    [InlineData(422, """{"status":422,"title":"Validation failed","detail":"No setting named x exists in this server's contract"}""")]
    [InlineData(404, """{"status":404,"title":"Not Found","detail":"unknown setting key"}""")]
    [InlineData(404, "")]
    public async Task AServerWithoutTheSettingHidesItAndStillReadsAutoPlay(int status, string refusal)
    {
        using var server = InOrder(
            // This device had a value before the server lost the setting.
            (200, """{"items":[{"key":"playback.buffering_quality_mode","value":"never","scope":"profile_device"}],"revision":30}"""),
            // Without Next episode's Off, then without this one too.
            (status, refusal),
            (status, refusal),
            (200, """{"items":[{"key":"playback.auto_play_next","value":false,"scope":"profile"}],"revision":20}"""));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        await feed.RefreshAsync();
        Assert.Equal(new BufferingQualitySetting(BufferingQualityMode.Never, true, true), feed.BufferingQuality);
        Assert.Equal(new BooleanSetting(false, false, true), await feed.RefreshAsync());
        Assert.Equal(new BufferingQualitySetting(), feed.BufferingQuality);
        Assert.DoesNotContain("keys=playback.buffering_quality_mode", server.Requests[3].Parameters);
        // The Show Next Up lead came with the first settings manifest, as auto-play did, so the retry keeps it; Skip
        // Credits did too, and Skip Intros (revision 7) predates the v2 settings API.
        Assert.Contains("keys=playback.next_up_prompt_seconds", server.Requests[3].Parameters);
        Assert.Contains("keys=playback.intro_skip_mode", server.Requests[3].Parameters);
        Assert.Contains("keys=playback.auto_skip_credits", server.Requests[3].Parameters);
    }

    [Fact]
    public void ModesRoundTripTheirWireValues()
    {
        Assert.Equal(["never", "ask", "always"], Enum.GetValues<BufferingQualityMode>().Select(BufferingQualityModes.Wire));
        foreach (var mode in Enum.GetValues<BufferingQualityMode>()) Assert.Equal(mode, BufferingQualityModes.FromWire(BufferingQualityModes.Wire(mode)));
        Assert.Null(BufferingQualityModes.FromWire("sometimes"));
        Assert.Equal(BufferingQualityMode.Always, BufferingQualityModes.Default);
    }
}
