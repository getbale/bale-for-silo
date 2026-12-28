using Bale.Core.Settings;
using static Bale.Core.Tests.SettingsTestSupport;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// playback.subtitle_appearance (contract schema subtitle-appearance.json), the text style bale_gpu draws converted
/// SubRip/WebVTT with, and Use Device Settings (DeviceCaptioningAppearance.kt).
/// </summary>
public class SubtitleAppearanceTests
{
    /// <summary>What the feed makes of a stored appearance, given as its JSON.</summary>
    private static async Task<SubtitleAppearanceSetting> ReadAsync(string stored)
    {
        using var server = InOrder($$"""{"items":[{"key":"playback.subtitle_appearance","value":{{stored}}}],"revision":30}""");
        using var api = Connect(server);
        var feed = new SubtitleSettingsFeed(api);
        await feed.RefreshAsync();
        return feed.Appearance;
    }

    [Fact]
    public void TheDefaultIsTheManifestsBoxAtSeventyFivePercent()
    {
        // Manifest default_value (revision 6: a 75% opaque box, not Android's local shadow fallback).
        Assert.Equal(new SubtitleAppearance(SubtitleFontSize.Large, "sans-serif", "#ffffff", 100, "#000000", SubtitleBackgroundStyle.Box, 75,
            false, "#000000", SubtitlePosition.Bottom), SubtitleAppearance.Default);
        Assert.Equal("playback.subtitle_appearance", SubtitleAppearance.Key);
    }

    [Fact]
    public async Task AStoredObjectIsASparseOverrideAndABadFieldKeepsOnlyItsOwnDefault()
    {
        var appearance = await ReadAsync("""
            {"fontSize":"xxlarge","fontFamily":"Helvetica Neue","fontColor":"#FF0000","textOpacity":0,"backgroundColor":"red","backgroundStyle":"outline",
            "backgroundOpacity":140,"textOutline":true,"textOutlineColor":"#1E3A5F","position":"lower-third","extra":"x"}
            """);
        Assert.Equal(new SubtitleAppearance(SubtitleFontSize.XXLarge, "Helvetica Neue", "#ff0000", 1, "#000000", SubtitleBackgroundStyle.Outline,
            100, true, "#1e3a5f", SubtitlePosition.LowerThird), appearance.Value);
        Assert.Equal(SubtitleAppearance.Default with { Position = SubtitlePosition.Top },
            (await ReadAsync("""{"position":"top","fontSize":"huge","fontFamily":"a;b","textOutline":"yes"}""")).Value);
        Assert.Equal(SubtitleAppearance.Default, (await ReadAsync("null")).Value);
        Assert.Equal(SubtitleAppearance.Default, (await ReadAsync("\"box\"")).Value);
    }

    [Fact]
    public void SanitizedKeepsColoursAndOpacitiesInsideTheSchema()
    {
        var odd = new SubtitleAppearance(FontColor: "white", BackgroundColor: "#12345", TextOutlineColor: "#ABCDEF", TextOpacity: 0,
            BackgroundOpacity: -5, FontFamily: " serif");
        Assert.Equal(new SubtitleAppearance(FontColor: "#ffffff", BackgroundColor: "#000000", TextOutlineColor: "#abcdef", TextOpacity: 1,
            BackgroundOpacity: 0), odd.Sanitized());
        Assert.Equal("ヒラギノ角ゴ ProN", (odd with { FontFamily = "ヒラギノ角ゴ ProN" }).Sanitized().FontFamily);
        foreach (var family in new[] { "", new string('a', 65), "Comic\"Sans" })
            Assert.Equal("sans-serif", (odd with { FontFamily = family }).Sanitized().FontFamily);
    }
}
