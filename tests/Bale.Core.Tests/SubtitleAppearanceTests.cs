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

    [Fact]
    public void TheDefaultDrawsAQuarterTransparentBlackBoxBehindWhiteText()
    {
        // ConvertOptions' 1920×1080 script: Large is the converter's former 60, the box one per cue (libass border style 4)
        // padded by an eighth of the size, 75% opaque (alpha 191, so ASS transparency 0x40), no outline.
        Assert.Equal(new SubtitleTextStyle("Arial", 60, 0x00FF_FFFF, 0x0000_0000, 0x4000_0000, 4, 0, 7.5f, 2, 54),
            SubtitleTextStyle.For(SubtitleAppearance.Default));
    }

    [Fact]
    public void BackgroundStylesFollowAndroidsCaptionStyle()
    {
        var yellow = SubtitleAppearance.Default with { FontColor = "#facc15", TextOpacity = 50, TextOutlineColor = "#1e3a5f" };
        // Box with Text Outline: the box and the outline, in the outline colour.
        var box = SubtitleTextStyle.For(yellow with { TextOutline = true, BackgroundColor = "#7f1d1d", BackgroundOpacity = 100 });
        Assert.Equal((4u, 3f, 0x001D_1D7Fu, 0x005F_3A1Eu), (box.BorderStyle, box.Outline, box.BackColour, box.OutlineColour));
        // 50% text: alpha 50 × 255 / 100 = 127, so ASS transparency 0x80.
        Assert.Equal(0x8015_CCFAu, box.PrimaryColour);
        // Drop Shadow wins over the outline: a shadow in the outline colour.
        var shadow = SubtitleTextStyle.For(yellow with { BackgroundStyle = SubtitleBackgroundStyle.Shadow, TextOutline = true });
        Assert.Equal((1u, 0f, 2f, 0x005F_3A1Eu), (shadow.BorderStyle, shadow.Outline, shadow.Shadow, shadow.BackColour));
        // Outline always outlines; No background only with Text Outline.
        var outline = SubtitleTextStyle.For(yellow with { BackgroundStyle = SubtitleBackgroundStyle.Outline });
        Assert.Equal((1u, 3f, 0f), (outline.BorderStyle, outline.Outline, outline.Shadow));
        var plain = SubtitleTextStyle.For(yellow with { BackgroundStyle = SubtitleBackgroundStyle.None });
        Assert.Equal((1u, 0f, 0f), (plain.BorderStyle, plain.Outline, plain.Shadow));
        var outlined = SubtitleTextStyle.For(yellow with { BackgroundStyle = SubtitleBackgroundStyle.None, TextOutline = true });
        Assert.Equal(3f, outlined.Outline);
        // A fully transparent box draws nothing: no box at all.
        var clear = SubtitleTextStyle.For(yellow with { BackgroundOpacity = 0 });
        Assert.Equal((1u, 0f), (clear.BorderStyle, clear.Shadow));
    }

    [Fact]
    public void SizesFamiliesAndPositionsMapToTheScript()
    {
        Assert.Equal([42u, 51u, 60u, 74u, 92u], Enum.GetValues<SubtitleFontSize>().Select(SubtitleTextStyle.FontSizeOf));
        Assert.Equal(["Arial", "Times New Roman", "Courier New", "Helvetica Neue"],
            new[] { "sans-serif", "serif", "monospace", "Helvetica Neue" }.Select(SubtitleTextStyle.FontNameOf));
        var top = SubtitleTextStyle.For(SubtitleAppearance.Default with { Position = SubtitlePosition.Top });
        Assert.Equal((8u, 54u), (top.Alignment, top.MarginV));
        var third = SubtitleTextStyle.For(SubtitleAppearance.Default with { Position = SubtitlePosition.LowerThird });
        Assert.Equal((2u, 194u), (third.Alignment, third.MarginV));
        Assert.Equal(51 / 8f, SubtitleTextStyle.For(SubtitleAppearance.Default with { FontSize = SubtitleFontSize.Medium }).Shadow);
        Assert.Equal(0xFF00_0000u, SubtitleTextStyle.AssColour("#000000", 0));
        Assert.Equal(0x00FF_8000u, SubtitleTextStyle.AssColour("#0080ff", 100));
    }

    [Fact]
    public void UseDeviceSettingsTakesTheConsolesCaptionStyle()
    {
        var app = new SubtitleAppearance(SubtitleFontSize.Small, "serif", "#22c55e", 80, "#1e3a5f", SubtitleBackgroundStyle.Shadow, 40, true,
            "#7f1d1d", SubtitlePosition.Top);
        // Everything Default: the system's 100% size (Large) and a box; the app's colours, opacities and family stay;
        // the outline only for a uniform edge; position is never a system setting.
        Assert.Equal(app with { FontSize = SubtitleFontSize.Large, BackgroundStyle = SubtitleBackgroundStyle.Box, TextOutline = false },
            new SystemCaptionStyle().Apply(app));
        var system = new SystemCaptionStyle("#FFFF00", 25, 1.5, SystemCaptionFont.MonospacedWithoutSerifs, SystemCaptionEdge.Uniform, "#000080", 0);
        Assert.Equal(new SubtitleAppearance(SubtitleFontSize.XLarge, "monospace", "#ffff00", 25, "#000080", SubtitleBackgroundStyle.None, 0, true,
            "#7f1d1d", SubtitlePosition.Top), system.Apply(app));
        Assert.Equal(SubtitleFontSize.Small, new SystemCaptionStyle(FontScale: 0.5).Apply(app).FontSize);
        Assert.Equal(SubtitleFontSize.XXLarge, new SystemCaptionStyle(FontScale: 2).Apply(app).FontSize);
        Assert.Equal("serif", new SystemCaptionStyle(Font: SystemCaptionFont.ProportionalWithSerifs).Apply(app).FontFamily);
        Assert.Equal("sans-serif", new SystemCaptionStyle(Font: SystemCaptionFont.ProportionalWithoutSerifs).Apply(app).FontFamily);
        Assert.Equal("serif", new SystemCaptionStyle(Font: SystemCaptionFont.Cursive).Apply(app).FontFamily);
        // A transparent system font still leaves something to pick back up (the schema's text opacity floor).
        Assert.Equal(1, new SystemCaptionStyle(FontOpacity: 0).Apply(app).TextOpacity);
        Assert.Equal(SubtitleBackgroundStyle.Box, new SystemCaptionStyle(BackgroundOpacity: 75).Apply(app).BackgroundStyle);
        Assert.False(new SystemCaptionStyle(Edge: SystemCaptionEdge.DropShadow).Apply(app).TextOutline);
    }
}
