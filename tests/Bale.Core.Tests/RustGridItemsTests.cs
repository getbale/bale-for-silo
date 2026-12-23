using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

/// <summary>The JSON of the cards C# fills itself, in Requests; Rust's are compared in <see cref="RustPortCatalogDifferentialTests"/>.</summary>
public class RustGridItemsTests
{
    private static string Json(string id, IReadOnlyList<RustGridBadge> badges, CardOverlayMetrics? metrics, CardOverlayPreset preset)
    {
        var card = new RustGridItem(id, "Title " + id, "Title " + id, null, null, false, null, badges);
        return RustDetailItems.Json(new("", null, null, [], [], "", ""), [], [new("Row", null, "poster", [card], [])], metrics, preset);
    }

    [Fact]
    public void TheJsonCarriesTheBadgeStyleAndItems()
    {
        var metrics = new CardOverlayMetrics(0.5, 10, 4, 2, 1, 3, 2, 8, 2, 700, 100, true, false, false);
        var badge = new RustGridBadge(CardOverlayPosition.LeftEdge, "4K", 1, 2, 3);
        var json = Json("e", [badge], metrics, CardOverlayPreset.Pill);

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
        using var doc = JsonDocument.Parse(Json("f", [], null, CardOverlayPreset.Band));
        Assert.Equal(JsonValueKind.Null, doc.RootElement.GetProperty("badge_style").ValueKind);
    }
}
