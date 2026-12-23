using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class RustGridItemsTests
{
    private static MediaCard Card(string id, double? progress = null, Uri? image = null) =>
        new(id, "series", "Title " + id, null, image, null, null, null, null, progress, null, null, null, [], null, null, null);

    /// <summary>A title page with one rail of one card.</summary>
    private static string Json(RustGridItem card, CardOverlayMetrics? metrics, CardOverlayPreset preset) =>
        RustDetailItems.Json(RustLandingItems.Hero(Card("page")), [], [new("Row", null, "poster", [card], [])], metrics, preset);

    [Fact]
    public void AStartedCardShowsProgressAndAPictureKeyedByItsAddress()
    {
        var item = RustLandingItems.Item(Card("a", 0.4, new Uri("https://example.invalid/a.jpg")), []);

        Assert.Equal("https://example.invalid/a.jpg", item.Picture);
        Assert.Equal(0.4, item.Progress);
        Assert.False(item.Watched);
        Assert.Null(item.EpisodesLeft);
    }

    [Fact]
    public void AnUnstartedCardWithoutArtHasNoProgressAndNoPicture()
    {
        var item = RustLandingItems.Item(Card("b", 0), []);

        Assert.Null(item.Picture);
        Assert.Null(item.Progress);
    }

    [Fact]
    public void AWatchedCardHidesItsEpisodesLeftLikeTheXamlCard()
    {
        var watched = Card("c") with { Flags = new Bale.Core.Detail.ItemFlags(false, false, true), EpisodesLeft = 3 };
        var unwatched = Card("d") with { EpisodesLeft = 3 };

        Assert.True(RustLandingItems.Item(watched, []).Watched);
        Assert.Null(RustLandingItems.Item(watched, []).EpisodesLeft);
        Assert.Equal(3, RustLandingItems.Item(unwatched, []).EpisodesLeft);
    }

    [Fact]
    public void ColoursAreArgb()
    {
        Assert.Equal(0x80102030u, RustGridItems.Argb(new CardOverlayColor(0x10, 0x20, 0x30, 0x80)));
    }

    [Fact]
    public void TheJsonCarriesTheBadgeStyleAndItems()
    {
        var metrics = new CardOverlayMetrics(0.5, 10, 4, 2, 1, 3, 2, 8, 2, 700, 100, true, false, false);
        var badge = new RustGridBadge(CardOverlayPosition.LeftEdge, "4K", 1, 2, 3);
        var json = Json(RustLandingItems.Item(Card("e"), [badge]), metrics, CardOverlayPreset.Pill);

        using var doc = JsonDocument.Parse(json);
        var style = doc.RootElement.GetProperty("badge_style");
        Assert.True(style.GetProperty("flush_edges").GetBoolean());
        Assert.False(style.GetProperty("band").GetBoolean());
        Assert.Equal(1, style.GetProperty("tracking").GetDouble(), 6);
        Assert.Equal(16, style.GetProperty("height").GetDouble(), 6);
        var item = doc.RootElement.GetProperty("sections")[0].GetProperty("cards")[0];
        Assert.Equal("e", item.GetProperty("id").GetString());
        Assert.Equal(JsonValueKind.Null, item.GetProperty("picture").ValueKind);
        var written = item.GetProperty("badges")[0];
        Assert.Equal("left_edge", written.GetProperty("position").GetString());
        Assert.Equal(3u, written.GetProperty("edge").GetUInt32());
    }

    [Fact]
    public void WithoutMetricsTheBadgeStyleIsNull()
    {
        using var doc = JsonDocument.Parse(Json(RustLandingItems.Item(Card("f"), []), null, CardOverlayPreset.Band));
        Assert.Equal(JsonValueKind.Null, doc.RootElement.GetProperty("badge_style").ValueKind);
    }

    [Fact]
    public void BadgeTextPutsTheSourceMarkFirstExceptOnPlate()
    {
        var badge = new CardOverlayBadge("imdb", CardOverlayPosition.TopLeft, "7.9", null, true, "icon", null, "IMDb");

        Assert.Equal("IMDB 7.9", RustGridItems.BadgeText(badge, CardOverlayPreset.Pill, true));
        Assert.Equal("7.9", RustGridItems.BadgeText(badge, CardOverlayPreset.Plate, true));
    }
}
