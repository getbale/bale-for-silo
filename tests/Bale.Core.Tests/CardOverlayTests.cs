using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class CardOverlayTests
{
    private static JsonElement Json(string text) => JsonDocument.Parse(text).RootElement.Clone();

    private static JsonElement Effective(string document) =>
        Json($$"""{"items":[{"key":"ui.card_overlays","value":{{document}}}]}""");

    private static JsonElement Config(string defaults) => Json($$"""{"enabled":true,"defaults":{{defaults}},"images":[]}""");

    private static readonly IReadOnlyDictionary<string, CardOverlayValue> Values = new Dictionary<string, CardOverlayValue>
    {
        ["resolution"] = new("4K", "2160p"),
        ["hdr"] = new("HDR10", "HDR10"),
        ["audio"] = new("ATMOS", "ATMOS"),
        ["release_type"] = new("BLURAY", "BLURAY"),
        ["year"] = new("1999"),
    };

    [Fact]
    public void ClassicAtTheReferenceWidthMatchesTheWebPreset()
    {
        var m = CardOverlayMetrics.Measure(CardOverlayPreset.Classic, null, 185, wide: false, 92.5, rasterScale: 1);

        Assert.Equal(1, m.Scale);
        Assert.Equal(10, m.FontSize);
        Assert.Equal(8, m.PaddingInline);
        Assert.Equal(2, m.PaddingBlock);
        Assert.Equal(1, m.Border);
        Assert.Equal(4, m.StackGap);
        Assert.Equal(8, m.EdgeInset);
        Assert.Equal(16, m.Height);
        Assert.Equal(8, m.Radius); // fully round
        Assert.Equal(600, m.Weight);
        Assert.Equal(25, m.Tracking);
        Assert.True(m.Uppercase);
    }

    [Fact]
    public void BalePosterScalesByWidthOver185WithADevicePixelHairline()
    {
        var m = CardOverlayMetrics.Measure(CardOverlayPreset.Classic, null, 92.5, wide: false, 92.5, rasterScale: 2);

        Assert.Equal(0.5, m.Scale);
        Assert.Equal(5, m.FontSize);
        Assert.Equal(4, m.PaddingInline);
        Assert.Equal(1, m.PaddingBlock);
        Assert.Equal(0.5, m.Border); // one device pixel at 1080p
        Assert.Equal(2, m.StackGap);
        Assert.Equal(4, m.EdgeInset);
        Assert.Equal(8, m.Height);
    }

    [Fact]
    public void WideCardsUseThePosterScale()
    {
        var poster = CardOverlayMetrics.Measure(CardOverlayPreset.Classic, null, 92.5, wide: false, 92.5, 2);
        var wide = CardOverlayMetrics.Measure(CardOverlayPreset.Classic, null, 192, wide: true, 92.5, 2);

        Assert.Equal(poster, wide);
    }

    [Fact]
    public void StyleSizeScalesContentButNotTheInset()
    {
        var style = new CardOverlayStyle(1.5, null, null, null, null, null, null, null, null);
        var m = CardOverlayMetrics.Measure(CardOverlayPreset.Pill, style, 185, false, 92.5, 1);

        Assert.Equal(15, m.FontSize);
        Assert.Equal(15, m.PaddingInline);
        Assert.Equal(6, m.PaddingBlock);
        Assert.Equal(6, m.StackGap);
        Assert.Equal(8, m.EdgeInset);
    }

    [Fact]
    public void ProfileDocumentWinsOverTheServerDefault()
    {
        var prefs = CardOverlayCalls.Read(
            Effective("""{"version":2,"preset":"square","items":{}}"""),
            Config("""{"version":2,"preset":"vibrant","items":{}}"""));

        Assert.Equal("profile", prefs.Source);
        Assert.Equal(CardOverlayPreset.Square, prefs.Preset);
    }

    [Fact]
    public void ServerDefaultAppliesWithoutAProfileDocument()
    {
        var prefs = CardOverlayCalls.Read(
            Json("""{"items":[{"key":"ui.card_overlays","value":null}]}"""),
            Config("""{"version":2,"preset":"plate","items":{}}"""));

        Assert.Equal("server-default", prefs.Source);
        Assert.Equal(CardOverlayPreset.Plate, prefs.Preset);
    }

    [Theory]
    [InlineData("""{}""")]
    [InlineData("""{"defaults":null}""")]
    [InlineData("""{"defaults":"not json"}""")]
    [InlineData("""{"defaults":{"version":2,"preset":"nonsense","items":{}}}""")]
    public void MissingOrInvalidDocumentFallsBackToClassic(string config)
    {
        var prefs = CardOverlayCalls.Read(default, Json(config));

        Assert.Equal(CardOverlayPreset.Classic, prefs.Preset);
        Assert.True(prefs.Enabled);
        Assert.Equal(["resolution", "hdr", "audio", "release_type"],
            prefs.Resolve(Values).Select(badge => badge.Id));
    }

    [Fact]
    public void DefaultLayoutStacksTopLeftAndBottomLeft()
    {
        var badges = CardOverlayPreferences.Default.Resolve(Values);

        Assert.Equal([CardOverlayPosition.TopLeft, CardOverlayPosition.TopLeft, CardOverlayPosition.TopLeft, CardOverlayPosition.BottomLeft],
            badges.Select(badge => badge.Position));
        Assert.Equal("built-in", CardOverlayPreferences.Default.Source);
    }

    [Fact]
    public void ItemsMoveReorderAndCombine()
    {
        var prefs = CardOverlayCalls.Read(default, Config("""
            {"version":2,"preset":"pill","order":["year","audio"],"items":{
              "year":{"enabled":true,"position":"bottom-right","accentColor":"#ff0000"},
              "resolution_hdr":{"enabled":true},
              "release_type":{"enabled":false}}}
            """));
        var values = new Dictionary<string, CardOverlayValue>(Values) { ["resolution_hdr"] = new("4K HDR") };

        var badges = prefs.Resolve(values);

        Assert.Equal(["year", "audio", "resolution_hdr"], badges.Select(badge => badge.Id));
        Assert.Equal(CardOverlayPosition.BottomRight, badges[0].Position);
        Assert.Equal("#ff0000", badges[0].Accent);
    }

    [Fact]
    public void LegacyFlatStringDocumentIsRead()
    {
        var prefs = CardOverlayCalls.Read(
            Effective("\"{\\\"year\\\":{\\\"enabled\\\":true},\\\"resolution\\\":{\\\"enabled\\\":false}}\""), default);

        Assert.Equal(CardOverlayPreset.Classic, prefs.Preset);
        Assert.Equal(["hdr", "audio", "release_type", "year"], prefs.Resolve(Values).Select(badge => badge.Id));
    }

    [Fact]
    public void CornerStacksStopAtThree()
    {
        var prefs = CardOverlayCalls.Read(default, Config("""
            {"version":2,"preset":"classic","items":{"video_codec":{"enabled":true},"audio_channels":{"enabled":true}}}
            """));
        var values = new Dictionary<string, CardOverlayValue>(Values)
        {
            ["video_codec"] = new("HEVC"), ["audio_channels"] = new("5.1"),
        };

        Assert.Equal(3, prefs.Resolve(values).Count(badge => badge.Position == CardOverlayPosition.TopLeft));
    }

    [Fact]
    public void DisabledOverlaysDrawNothing()
    {
        var prefs = CardOverlayCalls.Read(
            Json("""{"items":[{"key":"ui.card_overlays_enabled","value":false}]}"""), Json("""{"enabled":true}"""));

        Assert.Empty(prefs.Resolve(Values));
    }

    [Fact]
    public void CatalogValuesCarryOverlayFields()
    {
        var item = new CatalogItem
        {
            ContentId = "movie:1", Type = "movie", Title = "Film", Year = 2001,
            OverlaySummary = new CatalogItemOverlay { Resolution = "2160p", Hdr = "DV HDR10", ReleaseType = "BLURAY" },
        };

        var values = CardOverlayCalls.ValuesFromCatalog(item);

        Assert.Equal("BLURAY", values["release_type"].Label);
        Assert.Equal("2001", values["year"].Label);
        Assert.True(values.ContainsKey("resolution"));
        Assert.EndsWith("DV", values["resolution_hdr"].Label, StringComparison.Ordinal);
    }
}
