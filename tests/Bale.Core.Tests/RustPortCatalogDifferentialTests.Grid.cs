using System.Globalization;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

// A grid's cards and JSON. The glue around RustGridItemsReference (ExpectedGrid) was RustGridPage.xaml.cs's.
public sealed partial class RustPortCatalogDifferentialTests
{
    internal static readonly string[] Presets = ["minimal", "classic", "vibrant", "pill", "square", "plate", "band"];

    /// <summary>What RustGridPage's Show handed to bale_ui, from card <paramref name="from"/> on.</summary>
    private static string ExpectedGrid(IReadOnlyList<MediaCard> cards, int from, CardOverlayPreferences? prefs, double raster)
    {
        var poster = LayoutTokens.Xbox.Poster.Width;
        CardOverlayMetrics? metrics = prefs is null ? null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, poster, false, poster, raster);
        return RustGridItemsReference.Json(cards.Skip(from).Select(card => Item(card, Badges(card, prefs, metrics))).ToList(), metrics,
            prefs?.Preset ?? CardOverlayPreset.Classic);
    }

    private static RustGridItem Item(MediaCard card, IReadOnlyList<RustGridBadge> badges) => RustGridItemsReference.Item(card, badges) with
    {
        Picture = card.ImageUrl is { } image ? ArtworkIdentity.Of(image) : null,
    };

    /// <summary>The same cards in one row, or no row without a card.</summary>
    internal static void AssertSameGridCards(IReadOnlyList<MediaCard> expected, BaleCorePage page)
    {
        LandingRow[] rows = expected.Count == 0 ? [] : [LandingRow.Of(new MediaRow("", "", "", false, CardShape.Poster, expected))];
        AssertSameRows(rows, page);
    }

    /// <summary>The same JSON for a random badge document of the preset (null: no badges), and the pictures it names.</summary>
    internal static void AssertSameGridJson(IReadOnlyList<MediaCard> expected, BaleCorePage page, CatalogAnswerGenerator answers, string? preset)
    {
        var overlays = preset is null ? null : Overlays.Parse(answers.Overlays(BadgeImage, preset), enabled: answers.Pick(true, true, true, false));
        var languages = page.Languages().ToDictionary(code => code, LanguageName);
        foreach (var from in new[] { 0, expected.Count / 2, expected.Count })
        {
            var raster = answers.Pick(1, 1.5, 2);
            var count = answers.Pick<int?>(null, 1, 3);
            using var grid = page.Grid(new(from, count, overlays?.Dto, LayoutTokens.Xbox.Poster.Width, raster, languages));
            using var expectedDocument = JsonDocument.Parse(
                ExpectedGrid(expected.Take(from + count ?? expected.Count).ToList(), from, overlays?.Preferences, raster));
            using var actualDocument = JsonDocument.Parse(grid.Span.ToArray());
            AssertSameJson(expectedDocument.RootElement, actualDocument.RootElement, "$");
        }
        AssertSamePictures(expected.Select(card => card.ImageUrl), page);
    }

    /// <summary>A Collections list: the shelves with their names as rows, and the JSON with the same.</summary>
    internal static void AssertSameShelves(CollectionsPageReference expected, string libraryId, BaleCorePage page)
    {
        var (shelf, names, collections) = expected.Shelves();
        var cards = expected.Cards.Select((card, index) => card with
        {
            Collection = new CollectionTarget(card.ContentId, collections[index].UserCollection, collections[index].UserCollection ? null : libraryId, null),
        }).ToList();
        AssertSameRows(names.Select((name, row) => LandingRow.Of(new MediaRow(row.ToString(CultureInfo.InvariantCulture), name ?? "",
            CollectionRowsReference.SectionType, false, CardShape.Poster, cards.Where((_, index) => shelf[index] == row).ToList()))).ToList(), page);

        // Badges are asked for as for any grid, and not shown.
        var overlays = Overlays.Parse("""{"version": 2, "preset": "band", "items": {"year": {"enabled": true}}}""");
        foreach (var (from, count) in new (int, int?)[] { (0, null), (cards.Count / 2, null), (cards.Count / 2, 1) })
        {
            var asked = cards.Skip(from).Take(count ?? cards.Count).Select(card => Item(card, [])).ToList();
            var json = RustGridItemsReference.Json(asked, null, CardOverlayPreset.Classic, (names, shelf.Skip(from).ToList()));
            using var grid = page.Grid(new(from, count, overlays.Dto, LayoutTokens.Xbox.Poster.Width, 1.5, new Dictionary<string, string>()));
            using var expectedDocument = JsonDocument.Parse(json);
            using var actualDocument = JsonDocument.Parse(grid.Span.ToArray());
            AssertSameJson(expectedDocument.RootElement, actualDocument.RootElement, "$");
        }
        AssertSamePictures(cards.Select(card => card.ImageUrl), page);
    }

    private static void AssertSamePictures(IEnumerable<Uri?> images, BaleCorePage page)
    {
        // As on a landing, the last address of a picture counts.
        var pictures = new Dictionary<string, Uri>();
        foreach (var image in images.OfType<Uri>()) pictures[ArtworkIdentity.Of(image)] = image;
        var keys = pictures.Keys.Append("nowhere/x.png").ToArray();
        Assert.Equal(keys.Select(key => pictures.GetValueOrDefault(key)?.AbsoluteUri), page.Pictures(keys).Select(uri => uri?.AbsoluteUri));
    }
}
