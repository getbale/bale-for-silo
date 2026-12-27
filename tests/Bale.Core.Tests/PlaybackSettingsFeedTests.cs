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
    public async Task WritesADeviceOverrideAndDeletesItForTheProfileSetting()
    {
        using var server = InOrder(
            (200, """{"key":"playback.auto_play_next","value":false,"scope":"profile_device","revision":4}"""),
            (204, ""),
            (200, """{"items":[{"key":"playback.auto_play_next","value":true,"scope":"default","source":"default"}],"revision":5}"""));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new NextEpisodeSetting(NextEpisodeMode.Ask, true), await feed.SetNextEpisodeAsync(NextEpisodeMode.Ask));
        Assert.Equal(feed.AutoPlayNext, new BooleanSetting(false, true, true));
        await feed.UseProfileNextEpisodeAsync();
        Assert.Equal(new BooleanSetting(true, false, true), feed.AutoPlayNext);
        Assert.Equal("PUT", server.Requests[0].Method);
        Assert.Equal("/silo/api/v2/settings/values/playback.auto_play_next", server.Requests[0].Path);
        Assert.Contains("scope=profile_device", server.Requests[0].Parameters);
        Assert.Equal("""{"value":false}""", server.Requests[0].Body);
        Assert.Equal("DELETE", server.Requests[1].Method);
        Assert.Contains("scope=profile_device", server.Requests[1].Parameters);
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

    [Fact]
    public async Task SkipIntrosAndSkipCreditsWriteDeviceValuesAndUseProfileSettingDeletesThem()
    {
        using var server = InOrder(
            (200, """{"key":"playback.intro_skip_mode","value":"never","scope":"profile_device","revision":31}"""),
            (204, ""),
            (200, """{"items":[{"key":"playback.intro_skip_mode","value":"always","scope":"profile"}],"revision":32}"""),
            (200, """{"key":"playback.auto_skip_credits","value":true,"scope":"profile_device","revision":33}"""),
            (204, ""),
            (200, """{"items":[{"key":"playback.auto_skip_credits","value":false,"scope":"default"}],"revision":34}"""));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new IntroSkipSetting(IntroSkipMode.Never, true, true), await feed.SetIntroSkipModeAsync(IntroSkipMode.Never));
        Assert.Equal(IntroSkipMode.Never, feed.IntroSkip.Value);
        Assert.Equal(new IntroSkipSetting(IntroSkipMode.Always, false, true), await feed.UseProfileIntroSkipModeAsync());
        Assert.Equal(new BooleanSetting(true, true, true), await feed.SetAutoSkipCreditsAsync(true));
        Assert.True(feed.AutoSkipCredits.Value);
        Assert.Equal(new BooleanSetting(false, false, true), await feed.UseProfileAutoSkipCreditsAsync());

        Assert.Equal("PUT", server.Requests[0].Method);
        Assert.Equal("/silo/api/v2/settings/values/playback.intro_skip_mode", server.Requests[0].Path);
        Assert.Contains("scope=profile_device", server.Requests[0].Parameters);
        Assert.Equal("""{"value":"never"}""", server.Requests[0].Body);
        Assert.Equal("DELETE", server.Requests[1].Method);
        Assert.Equal("/silo/api/v2/settings/values/playback.intro_skip_mode", server.Requests[1].Path);
        Assert.Contains("scope=profile_device", server.Requests[1].Parameters);
        Assert.Equal("PUT", server.Requests[3].Method);
        Assert.Equal("/silo/api/v2/settings/values/playback.auto_skip_credits", server.Requests[3].Path);
        Assert.Contains("scope=profile_device", server.Requests[3].Parameters);
        Assert.Equal("""{"value":true}""", server.Requests[3].Body);
        Assert.Equal("DELETE", server.Requests[4].Method);
        Assert.Equal("/silo/api/v2/settings/values/playback.auto_skip_credits", server.Requests[4].Path);
        Assert.Contains("scope=profile_device", server.Requests[4].Parameters);
    }

    [Fact]
    public async Task ShowNextUpWritesADeviceValueAndUseProfileSettingDeletesIt()
    {
        // TvSettingsScreen.kt PlaybackPicker.NextUpPrompt: a pick stores this device's value; "Use profile setting" deletes it.
        using var server = InOrder(
            (200, """{"key":"playback.next_up_prompt_seconds","value":60,"scope":"profile_device","revision":31}"""),
            (204, ""),
            (200, """{"items":[{"key":"playback.next_up_prompt_seconds","value":10,"scope":"profile"}],"revision":32}"""),
            (200, """{"key":"playback.next_up_prompt_seconds","value":120,"scope":"profile_device","revision":33}"""));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new IntegerSetting(60, true, true), await feed.SetNextUpPromptSecondsAsync(60));
        Assert.Equal(new IntegerSetting(60, true, true), feed.NextUpPromptSeconds);
        Assert.Equal(new IntegerSetting(10, false, true), await feed.UseProfileNextUpPromptSecondsAsync());
        Assert.Equal(new IntegerSetting(10, false, true), feed.NextUpPromptSeconds);
        // The contract's range is 0–120 s.
        Assert.Equal(new IntegerSetting(120, true, true), await feed.SetNextUpPromptSecondsAsync(600));

        Assert.Equal("PUT", server.Requests[0].Method);
        Assert.Equal("/silo/api/v2/settings/values/playback.next_up_prompt_seconds", server.Requests[0].Path);
        Assert.Contains("scope=profile_device", server.Requests[0].Parameters);
        Assert.Equal("""{"value":60}""", server.Requests[0].Body);
        Assert.Equal("DELETE", server.Requests[1].Method);
        Assert.Equal("/silo/api/v2/settings/values/playback.next_up_prompt_seconds", server.Requests[1].Path);
        Assert.Contains("scope=profile_device", server.Requests[1].Parameters);
        Assert.Equal("GET", server.Requests[2].Method);
        Assert.Equal("""{"value":120}""", server.Requests[3].Body);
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
    public async Task UseProfileSettingDropsBothOfThisDevicesValuesEvenWhenItHasOnlyOne()
    {
        // The server answers 404 for a value it doesn't have.
        using var server = InOrder((200, NextEpisodeRows(false, false, "profile_device")), (204, ""), (404, "{}"), (200, NextEpisodeRows(true, false)));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        await feed.RefreshAsync();
        Assert.Equal(new NextEpisodeSetting(NextEpisodeMode.Ask, false, true), await feed.UseProfileNextEpisodeAsync());
        Assert.Equal(["DELETE next_up_enabled", "DELETE auto_play_next"], Changes(server));
    }

    [Fact]
    public async Task TheAudioLanguageIsStoredOnTheServerForThisDevice()
    {
        static string Row(string value, string scope) =>
            $$"""{"items":[{"key":"playback.audio_language","value":{{value}},"scope":"{{scope}}","suggested_values":["en","ko"]}],"revision":35}""";
        using var server = InOrder((200, Row("\"en\"", "profile")), (200, Stored), (200, Stored), (200, Row("\"x-silo-original\"", "profile_device")),
            (204, ""), (200, Row("null", "default")));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new AudioLanguageSetting(), feed.AudioLanguage);
        await feed.RefreshAsync();
        Assert.Equal(new AudioLanguageSetting("en", false, true, true), feed.AudioLanguage);
        Assert.Equal(["en", "ko"], feed.AudioLanguageSuggestions);
        Assert.Equal(new AudioLanguageSetting("ja", true, true, true), await feed.SetAudioLanguageAsync("ja"));
        // The original language of each title is a value of its own to store, and no language to look for.
        Assert.Equal(new AudioLanguageSetting("", true, true, true), await feed.SetAudioLanguageAsync(SettingsLanguages.AudioOriginal));
        await feed.RefreshAsync();
        Assert.Equal(new AudioLanguageSetting("", true, true, true), feed.AudioLanguage);
        Assert.Equal(new AudioLanguageSetting("", false, true, true), await feed.UseProfileAudioLanguageAsync());
        Assert.Equal(["PUT audio_language {\"value\":\"ja\"}", "PUT audio_language {\"value\":\"x-silo-original\"}", "DELETE audio_language"],
            Changes(server));
        Assert.All(server.Requests.Where(request => request.Method != "GET"), request => Assert.Contains("scope=profile_device", request.Parameters));
        feed.Reset();
        Assert.Equal(new AudioLanguageSetting(), feed.AudioLanguage);
        Assert.Empty(feed.AudioLanguageSuggestions);
    }

    [Fact]
    public void ShowNextUpOffersTheTvChoicesWithTheirLabels()
    {
        // TvSettingsScreen.kt NextUpPromptOptions and nextUpPromptLabel (settings_nextUp_atEnd and the plurals).
        Assert.Equal([0, 10, 30, 60, 120], NextUpPromptChoices.Seconds);
        Assert.Equal(["At end", "10 seconds before end", "30 seconds before end", "1 minute before end", "2 minutes before end"],
            NextUpPromptChoices.Seconds.Select(NextUpPromptChoices.Label));
        Assert.Equal("1 second before end", NextUpPromptChoices.Label(1));
        Assert.Equal("45 seconds before end", NextUpPromptChoices.Label(45));
        Assert.Equal("1 minute before end", NextUpPromptChoices.Label(90));
        Assert.Equal("At end", NextUpPromptChoices.Label(-5));
        Assert.Equal("Show Next Up", NextUpPromptChoices.Title);
        Assert.Equal(30, NextUpPromptChoices.Default);
    }

    [Fact]
    public void ShowNextUpChecksUseProfileSettingUntilThisDeviceHasItsOwnChoice()
    {
        Assert.Equal("profile", NextUpPromptChoices.SelectedId(new IntegerSetting(30)));
        Assert.Equal("profile", NextUpPromptChoices.SelectedId(new IntegerSetting(60, false, true)));
        Assert.Equal("60", NextUpPromptChoices.SelectedId(new IntegerSetting(60, true, true)));
        Assert.Equal("0", NextUpPromptChoices.SelectedId(new IntegerSetting(0, true, true)));
        // A device value set elsewhere that is not a choice checks none (the sheet focuses its first row).
        Assert.Null(NextUpPromptChoices.SelectedId(new IntegerSetting(45, true, true)));
        Assert.Equal(120, NextUpPromptChoices.FromId("120"));
        Assert.Equal(0, NextUpPromptChoices.FromId("0"));
        Assert.Null(NextUpPromptChoices.FromId("profile"));
        Assert.Null(NextUpPromptChoices.FromId("45"));
        Assert.Null(NextUpPromptChoices.FromId("-10"));
        Assert.Null(NextUpPromptChoices.FromId(null));
    }

    [Fact]
    public void IntroSkipModesRoundTripTheirWireValuesAndLabels()
    {
        Assert.Equal(["never", "ask", "always"], IntroSkipModes.All.Select(IntroSkipModes.Wire));
        Assert.Equal(["Never", "Ask to skip", "Skip automatically"], IntroSkipModes.All.Select(IntroSkipModes.Label));
        foreach (var mode in IntroSkipModes.All) Assert.Equal(mode, IntroSkipModes.FromWire(IntroSkipModes.Wire(mode)));
        Assert.Null(IntroSkipModes.FromWire("countdown"));
        Assert.Null(IntroSkipModes.FromWire(null));
        Assert.Equal(IntroSkipMode.Ask, IntroSkipModes.Default);
        Assert.Equal("playback.intro_skip_mode", IntroSkipModes.Key);
        Assert.Equal("Skip Intros", IntroSkipModes.Title);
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
            (204, ""),
            // Without Next episode's Off, then without this one too.
            (status, refusal),
            (status, refusal),
            (200, """{"items":[{"key":"playback.auto_play_next","value":false,"scope":"profile"}],"revision":20}"""));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        await feed.SetBufferingQualityModeAsync(BufferingQualityMode.Never);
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
    public async Task APickStoresADeviceValueAndUseProfileSettingDeletesIt()
    {
        using var server = InOrder(
            (200, """{"key":"playback.buffering_quality_mode","value":"ask","scope":"profile_device","revision":31}"""),
            (204, ""),
            (200, """
                {"items":[{"key":"playback.auto_play_next","value":true,"scope":"default"},
                {"key":"playback.buffering_quality_mode","value":"never","scope":"profile"}],"revision":32}
                """));
        using var api = Connect(server);
        var feed = new PlaybackSettingsFeed(api);
        Assert.Equal(new BufferingQualitySetting(BufferingQualityMode.Ask, true, true), await feed.SetBufferingQualityModeAsync(BufferingQualityMode.Ask));
        Assert.Equal(BufferingQualityMode.Ask, feed.BufferingQuality.Value);
        Assert.Equal(new BufferingQualitySetting(BufferingQualityMode.Never, false, true), await feed.UseProfileBufferingQualityModeAsync());
        Assert.Equal("PUT", server.Requests[0].Method);
        Assert.Equal("/silo/api/v2/settings/values/playback.buffering_quality_mode", server.Requests[0].Path);
        Assert.Contains("scope=profile_device", server.Requests[0].Parameters);
        Assert.Equal("""{"value":"ask"}""", server.Requests[0].Body);
        Assert.Equal("DELETE", server.Requests[1].Method);
        Assert.Contains("scope=profile_device", server.Requests[1].Parameters);
    }

    [Fact]
    public void ModesRoundTripTheirWireValuesAndLabels()
    {
        Assert.Equal(["never", "ask", "always"], BufferingQualityModes.All.Select(BufferingQualityModes.Wire));
        Assert.Equal(["Never", "Ask first", "Automatically"], BufferingQualityModes.All.Select(BufferingQualityModes.Label));
        foreach (var mode in BufferingQualityModes.All) Assert.Equal(mode, BufferingQualityModes.FromWire(BufferingQualityModes.Wire(mode)));
        Assert.Null(BufferingQualityModes.FromWire("sometimes"));
        Assert.Equal(BufferingQualityMode.Always, BufferingQualityModes.Default);
    }
}
