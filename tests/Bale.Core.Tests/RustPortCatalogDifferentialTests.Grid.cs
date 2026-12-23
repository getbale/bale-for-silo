using System.Globalization;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

// A grid's cards and JSON. RustGridPage.xaml.cs, which this project can't reference, has the glue around RustGridItems.
public sealed partial class RustPortCatalogDifferentialTests
{
    internal static readonly string[] Presets = ["minimal", "classic", "vibrant", "pill", "square", "plate", "band"];

    /// <summary>What RustGridPage's Show hands to bale_ui, from card <paramref name="from"/> on.</summary>
    private static string ExpectedGrid(IReadOnlyList<MediaCard> cards, int from, CardOverlayPreferences? prefs, double raster)
    {
        var poster = LayoutTokens.Xbox.Poster.Width;
        CardOverlayMetrics? metrics = prefs is null ? null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, poster, false, poster, raster);
        return RustGridItems.Json(cards.Skip(from).Select(card => RustGridItems.From(card, Badges(card, prefs, metrics)) with
        {
            Picture = card.ImageUrl is { } image ? ArtworkIdentity.Of(image) : null,
        }), metrics, prefs?.Preset ?? CardOverlayPreset.Classic);
    }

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
            using var grid = page.Grid(new(from, overlays?.Dto, LayoutTokens.Xbox.Poster.Width, raster, languages));
            using var expectedDocument = JsonDocument.Parse(ExpectedGrid(expected, from, overlays?.Preferences, raster));
            using var actualDocument = JsonDocument.Parse(grid.Span.ToArray());
            AssertSameJson(expectedDocument.RootElement, actualDocument.RootElement, "$");
        }
        AssertSamePictures(expected.Select(card => card.ImageUrl), page);
    }

    /// <summary>A Collections list: the shelves of <see cref="RustGridPages.Shelves"/> as rows, and the JSON with their names.</summary>
    internal static void AssertSameShelves(SearchResultPage expected, string libraryId, BaleCorePage page)
    {
        var (shelf, names, collections) = RustGridPages.Shelves(expected.CollectionSections!);
        var cards = expected.Cards.Select((card, index) => card with
        {
            Collection = new CollectionTarget(card.ContentId, collections[index].UserCollection, collections[index].UserCollection ? null : libraryId, null),
        }).ToList();
        AssertSameRows(names.Select((name, row) => LandingRow.Of(new MediaRow(row.ToString(CultureInfo.InvariantCulture), name ?? "",
            CollectionRows.SectionType, false, CardShape.Poster, cards.Where((_, index) => shelf[index] == row).ToList()))).ToList(), page);

        // Badges are asked for as for any grid, and not shown.
        var overlays = Overlays.Parse("""{"version": 2, "preset": "band", "items": {"year": {"enabled": true}}}""");
        foreach (var from in new[] { 0, cards.Count / 2 })
        {
            var json = RustGridItems.Json(cards.Select((card, index) => RustGridItems.From(card, []) with
            {
                Picture = card.ImageUrl is { } image ? ArtworkIdentity.Of(image) : null, Section = shelf[index],
            }).Skip(from), null, CardOverlayPreset.Classic, names);
            using var grid = page.Grid(new(from, overlays.Dto, LayoutTokens.Xbox.Poster.Width, 1.5, new Dictionary<string, string>()));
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
