using Bale.Core.Profiles;
using Bale.Core.Settings;
using static Bale.Core.Tests.SettingsTestSupport;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// The subtitle settings as the player and Auto read them, and Use Device Settings. The changes the Settings page makes are
/// tested in native/bale-core/src/viewer_settings/tests.rs.
/// </summary>
public sealed partial class SubtitleSettingsFeedTests
{
    private const string Effective = """
        {"items":[
          {"key":"playback.subtitle_language","value":"pt-BR","scope":"profile","source":"stored","suggested_values":["en","ja",""]},
          {"key":"playback.subtitle_mode","value":"Always","scope":"profile_device","source":"stored"},
          {"key":"playback.show_forced_subtitles","value":false,"scope":"profile","source":"stored"},
          {"key":"playback.subtitle_appearance","value":{"fontSize":"small","fontColor":"#FACC15","backgroundStyle":"shadow","bogus":1},"scope":"profile_device","source":"stored"}
        ],"revision":30}
        """;

    [Fact]
    public async Task ReadsTheFourKeysInOneEffectiveRead()
    {
        using var server = InOrder((200, Effective));
        using var api = Connect(server);
        var feed = new SubtitleSettingsFeed(api);
        Assert.Equal(new SubtitlePreferences(), feed.Preferences);
        Assert.Equal(new SubtitleAppearanceSetting(SubtitleAppearance.Default), feed.Appearance);

        Assert.Equal(new SubtitlePreferences("pt-BR", SubtitleMode.Always, false, true), await feed.RefreshAsync());
        // A sparse stored object merges over the contract default; a property the schema does not know is ignored.
        Assert.Equal(new SubtitleAppearanceSetting(
            SubtitleAppearance.Default with { FontSize = SubtitleFontSize.Small, FontColor = "#facc15", BackgroundStyle = SubtitleBackgroundStyle.Shadow },
            DeviceOverride: true, Known: true), feed.Appearance);

        var request = server.Requests.Single();
        Assert.Equal("/silo/api/v2/settings/values/effective", request.Path);
        foreach (var key in new[] { "playback.subtitle_language", "playback.subtitle_mode", "playback.show_forced_subtitles", "playback.subtitle_appearance" })
            Assert.Contains("keys=" + key, request.Parameters);
    }

    [Fact]
    public async Task UnsetAndUnknownValuesReadAsTheContractDefaults()
    {
        // The legacy empty string means unset; a mode Bale does not know is the default; an unset language is "".
        using var server = InOrder(
            (200, """
                {"items":[{"key":"playback.subtitle_language","value":null,"scope":"default","source":"default"},
                {"key":"playback.subtitle_mode","value":"","scope":"profile"},
                {"key":"playback.subtitle_appearance","value":"box","scope":"profile"}],"revision":13}
                """),
            (200, """{"items":[{"key":"playback.subtitle_language","value":"Off","scope":"profile"},{"key":"playback.subtitle_mode","value":"forced_only"}],"revision":30}"""));
        using var api = Connect(server);
        var feed = new SubtitleSettingsFeed(api);
        Assert.Equal(new SubtitlePreferences(Known: true), await feed.RefreshAsync());
        // A value that is not an object is the default.
        Assert.Equal(new SubtitleAppearanceSetting(SubtitleAppearance.Default, false, true), feed.Appearance);
        Assert.Equal(new SubtitlePreferences(Known: true), await feed.RefreshAsync());
    }

    [Fact]
    public async Task AFailedReadThrowsAndKeepsTheLastValues()
    {
        using var server = InOrder(
            (200, Effective),
            (500, """{"type":"about:blank","title":"Internal Server Error","status":500}"""));
        using var api = Connect(server);
        var feed = new SubtitleSettingsFeed(api);
        await feed.RefreshAsync();
        var known = feed.Preferences;
        await Assert.ThrowsAnyAsync<Exception>(() => feed.RefreshAsync());
        Assert.Equal(known, feed.Preferences);
        api.ForgetSettings();
        Assert.Equal(new SubtitlePreferences(), feed.Preferences);
        Assert.Equal(new SubtitleAppearanceSetting(SubtitleAppearance.Default), feed.Appearance);
    }

    [Fact]
    public void UseDeviceSettingsIsStoredOnThisDevicePerServerAndProfile()
    {
        var memory = new FakeSettingsMemory();
        var profile = "a";
        using var server = InOrder(Array.Empty<string>());
        using var api = Connect(server);
        var feed = new SubtitleSettingsFeed(api, () => "https://example.com/silo/\n" + profile) { Memory = memory };
        Assert.False(feed.MatchDevice);
        Assert.True(feed.SetMatchDevice(true));
        Assert.True(feed.MatchDevice);
        Assert.Equal(("subtitles_match_device", "https://example.com/silo/\na"), Assert.Single(memory.Values.Keys));
        profile = "b";
        Assert.False(feed.MatchDevice);
        profile = "a";
        Assert.True(feed.SetMatchDevice(false));
        Assert.False(feed.MatchDevice);
        // Without a profile nothing is stored.
        var none = new SubtitleSettingsFeed(api, () => null) { Memory = memory };
        Assert.False(none.SetMatchDevice(true));
        Assert.False(none.MatchDevice);
    }
}
