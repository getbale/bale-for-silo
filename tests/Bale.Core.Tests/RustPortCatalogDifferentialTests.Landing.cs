using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.Native;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;
using Bale.Xbox.Services;
using BrowseFocus = Bale.Core.Browse.BrowseFocus;
using BrowseReturnTarget = Bale.Core.Browse.BrowseReturnTarget;

namespace Bale.Core.Tests;

// The landing's JSON, focus and picture addresses. The glue around RustLandingItemsReference (ShowRows, ColumnOf and
// Badges) was RustLandingPage.xaml.cs's; RustUi.PictureKey is still there.
public sealed partial class RustPortCatalogDifferentialTests
{
    private const string BadgeImage = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.webp";

    /// <summary>The profile's badge settings for both sides.</summary>
    internal sealed record Overlays(CardOverlayPreferences Preferences, CardOverlayPreferencesDto Dto)
    {
        public static Overlays Parse(string document, bool enabled = true)
        {
            var effective = JsonDocument.Parse("{\"items\": [{\"key\": \"ui.card_overlays\", \"value\": " + document
                + "}, {\"key\": \"ui.card_overlays_enabled\", \"value\": " + (enabled ? "true" : "false") + "}]}").RootElement;
            var config = JsonDocument.Parse("{\"images\": [{\"ref\": \"" + BadgeImage + "\", \"width\": 10, \"height\": 10}]}").RootElement;
            return new(CardOverlayPreferences.FromResponses(effective, config), BaleCoreCardOverlay.FromResponses(effective, config));
        }
    }

    /// <summary>What ShowRows hands to bale_ui, and the picture addresses it keeps.</summary>
    private static string ExpectedLanding(IReadOnlyList<LandingRow> media, CardOverlayPreferences? prefs, double raster,
        IReadOnlyDictionary<string, PageRowFocus> remembered, Dictionary<string, Uri> pictures)
    {
        var poster = LayoutTokens.Xbox.Poster.Width;
        CardOverlayMetrics? metrics = prefs is null ? null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, poster, false, poster, raster);
        CardOverlayMetrics? wideMetrics = prefs is null ? null
            : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, LayoutTokens.Xbox.Wide.Width, true, poster, raster);
        var rows = media.Select(row => RustLandingItemsReference.Row(row, card => card.IsCollection ? []
            : Badges(card, prefs, row.Shell.Shape == CardShape.Poster ? metrics : wideMetrics))).ToList();
        for (var i = 0; i < rows.Count; i++)
        {
            if (remembered.TryGetValue(media[i].Shell.Id, out var saved))
                rows[i] = rows[i] with { Column = ColumnOf(media[i].Row, saved.Key), Slot = saved.Slot };
        }
        return RustLandingItemsReference.Json(rows, metrics, prefs?.Preset ?? CardOverlayPreset.Classic, wideMetrics, url =>
        {
            if (!Uri.TryCreate(url, UriKind.Absolute, out var uri)) return url;
            var key = ArtworkIdentity.Of(uri);
            pictures[key] = uri;
            return key;
        });
    }

    private static int ColumnOf(MediaRow row, string? key)
    {
        if (key is null) return 0;
        if (key == BrowseFocus.ExploreAllKey) return row.OffersExploreAll ? row.Cards.Count : 0;
        for (var i = 0; i < row.Cards.Count; i++)
            if (Reference.BrowseFocus.CardKey(row, row.Cards[i]) == key) return i;
        return 0;
    }

    internal static IReadOnlyList<RustGridBadge> Badges(MediaCard card, CardOverlayPreferences? prefs, CardOverlayMetrics? metrics)
    {
        if (prefs is null || metrics is not { } m) return [];
        return prefs.Resolve(card.OverlayValues).Select(badge =>
        {
            var (fill, ink, edge) = CardOverlayColors.ColorsFor(prefs, badge);
            return new RustGridBadge(badge.Position, RustGridItemsReference.BadgeText(badge, prefs.Preset, m.Uppercase),
                RustGridItemsReference.Argb(fill), RustGridItemsReference.Argb(ink), RustGridItemsReference.Argb(edge));
        }).ToList();
    }

    /// <summary>CardOverlayValues.LanguageName for a code that isn't blank.</summary>
    internal static string LanguageName(string code)
    {
        try { return CultureInfo.GetCultureInfo(code).DisplayName; }
        catch (CultureNotFoundException) { return code; }
    }

    /// <summary>The landing both sides agree on.</summary>
    private static JsonElement AssertSameLanding(IReadOnlyList<LandingRow> expected, BaleCorePage page, Overlays? overlays, double raster = 1.5,
        IReadOnlyDictionary<string, PageRowFocus>? remembered = null)
    {
        remembered ??= new Dictionary<string, PageRowFocus>();
        var pictures = new Dictionary<string, Uri>();
        var expectedJson = ExpectedLanding(expected, overlays?.Preferences, raster, remembered, pictures);

        var languages = page.Languages();
        Assert.Equal(expected.SelectMany(row => row.Cards).Select(card => card.Card.OverlayValues.TryGetValue("original_language", out var value) ? value.Key : null)
            .OfType<string>().Distinct(), languages);
        // LandingRows gives the page the same options.
        using (var rows = new LandingRows(page, incomplete: false, digest: null).Hold())
        using (var asked = rows.Landing(LayoutTokens.Xbox, overlays?.Preferences, raster, remembered))
        using (var again = page.Landing(new(overlays?.Dto, LayoutTokens.Xbox.Poster.Width, LayoutTokens.Xbox.Wide.Width, raster, remembered,
            languages.ToDictionary(code => code, LanguageName))))
            Assert.True(asked.Span.SequenceEqual(again.Span));
        using var landing = page.Landing(new(overlays?.Dto, LayoutTokens.Xbox.Poster.Width, LayoutTokens.Xbox.Wide.Width, raster, remembered,
            languages.ToDictionary(code => code, LanguageName)));
        using var expectedDocument = JsonDocument.Parse(expectedJson);
        using var actualDocument = JsonDocument.Parse(landing.Span.ToArray());
        AssertSameJson(expectedDocument.RootElement, actualDocument.RootElement, "$");

        var keys = pictures.Keys.Append("nowhere/x.png").ToArray();
        Assert.Equal(keys.Select(key => pictures.GetValueOrDefault(key)?.AbsoluteUri), page.Pictures(keys).Select(uri => uri?.AbsoluteUri));
        return expectedDocument.RootElement.Clone();
    }

    /// <summary>What a landing's cards draw of other art: "poster", "title" or "title with background", one per card.</summary>
    private static IEnumerable<string> ArtKinds(JsonElement landing) =>
        from row in landing.GetProperty("rows").EnumerateArray()
        from card in row.GetProperty("cards").EnumerateArray()
        where card.TryGetProperty("art", out _)
        let art = card.GetProperty("art")
        select art.GetProperty("kind").GetString() + (art.TryGetProperty("background", out _) ? " with background" : "");

    /// <summary>The same JSON value: members in any order, numbers as doubles.</summary>
    internal static void AssertSameJson(JsonElement expected, JsonElement actual, string path)
    {
        Assert.True(expected.ValueKind == actual.ValueKind, $"{path}: {expected} is not {actual}");
        switch (expected.ValueKind)
        {
            case JsonValueKind.Object:
                Assert.True(expected.EnumerateObject().Select(member => member.Name).Order().SequenceEqual(
                    actual.EnumerateObject().Select(member => member.Name).Order()), $"{path}: other members");
                foreach (var member in expected.EnumerateObject()) AssertSameJson(member.Value, actual.GetProperty(member.Name), path + "." + member.Name);
                break;
            case JsonValueKind.Array:
                Assert.True(expected.GetArrayLength() == actual.GetArrayLength(), $"{path}: {expected} is not {actual}");
                for (var i = 0; i < expected.GetArrayLength(); i++) AssertSameJson(expected[i], actual[i], $"{path}[{i}]");
                break;
            case JsonValueKind.Number:
                Assert.True(expected.GetDouble().Equals(actual.GetDouble()), $"{path}: {expected} is not {actual}");
                break;
            default:
                Assert.True(expected.ToString() == actual.ToString(), $"{path}: {expected} is not {actual}");
                break;
        }
    }

    private static void AssertSameFocus(IReadOnlyList<LandingRow> landing, BaleCorePage page, Random rng)
    {
        var expected = landing.Select(row => row.Row).ToList();
        Assert.Null(page.Focus(null));
        for (var row = -1; row <= expected.Count; row++)
        {
            var cards = row >= 0 && row < expected.Count ? expected[row].Cards.Count : 0;
            for (var column = -1; column <= cards + 1; column++)
            {
                var target = RustLandingItemsReference.Target(expected, row, column);
                Assert.Equal(target, page.Target(row, column));
                if (target is null) continue;
                // As remembered, after the row went, after the card went, and with indexes from another time.
                foreach (var remembered in new[] { target, target with { SectionId = "gone" }, target with { ItemId = "gone" },
                    target with { SectionIndex = rng.Next(-2, 9), ItemIndex = rng.Next(-2, 30), ItemId = rng.Next(2) == 0 ? target.ItemId : "gone" } })
                {
                    Assert.Equal(RustLandingItemsReference.Focus(expected, remembered),
                        page.Focus(remembered) is { } position ? (position.Row, position.Column) : null);
                }
            }
        }
    }

    /// <summary>Where focus goes, what is preloaded and the first AV1 title, as the C# rows have them.</summary>
    private static void AssertSameAnswers(IReadOnlyList<LandingRow> landing, LandingRows rows)
    {
        var expected = landing.Select(row => row.Row).ToList();
        Assert.Null(rows.Focus(null));
        if (expected.Count > 0 && RustLandingItemsReference.Target(expected, expected.Count - 1, 0) is { } last)
            Assert.Equal(RustLandingItemsReference.Focus(expected, last), rows.Focus(last));

        static string? Badge(MediaCard card, string id) => card.OverlayValues.TryGetValue(id, out var value) ? value.Label : null;
        var av1 = expected.SelectMany(row => row.Cards).FirstOrDefault(card => string.Equals(Badge(card, "video_codec"), "AV1", StringComparison.OrdinalIgnoreCase));
        Assert.Equal(av1 is null ? null : new Av1Title(Badge(av1, "resolution"), Badge(av1, "hdr")), rows.Av1Title());

        var previews = rows.Previews();
        Assert.Equal(expected.Select(row => (row.Id, row.Title, row.TotalCount > 0 ? row.TotalCount : row.Cards.Count)),
            previews.Select(preview => (preview.Id, preview.Title, preview.Count)));
        Assert.Equal(expected.Select(row => row.Cards.Select(card => card.BackdropUrl ?? card.ImageUrl).OfType<Uri>().Take(3)),
            previews.Select(preview => preview.Pictures));

        for (var row = 0; row < expected.Count; row++)
        {
            var cards = expected[row].Cards;
            for (var column = 0; column < cards.Count; column++)
            {
                var around = new List<string>();
                for (var i = Math.Max(0, column - 2); i <= Math.Min(cards.Count - 1, column + 2); i++)
                {
                    if (!cards[i].IsCollection) around.Add(cards[i].ContentId);
                    if (cards[i].Type == "episode" && cards[i].SeriesId is { } series) around.Add(series);
                }
                Assert.Equal(around, rows.TitlesAround(row, column));
                AssertSameUses(expected[row], cards[column], rows.MediaCard(row, column));
            }
            Assert.Null(rows.MediaCard(row, cards.Count));
        }
        Assert.Empty(rows.TitlesAround(expected.Count, 0));
    }

    /// <summary>The hero, the menu, the reader and the player make the same of both cards.</summary>
    private static void AssertSameUses(MediaRow row, MediaCard expected, MediaCard? actual)
    {
        Assert.NotNull(actual);
        Assert.Equal(JsonSerializer.Serialize(RustLandingItems.Hero(expected)), JsonSerializer.Serialize(RustLandingItems.Hero(actual)));
        Assert.Equal(CardMenu.ForCard(expected, home: true, row.SectionType, landing: true), CardMenu.ForCard(actual, home: true, row.SectionType, landing: true));
        Assert.Equal(HomeCardDismissal.For(expected), HomeCardDismissal.For(actual));
        Assert.Equal(SynopsisReaderContent.FromCard(expected), SynopsisReaderContent.FromCard(actual));
        Assert.Equal(CardMenu.PlayTarget(expected), CardMenu.PlayTarget(actual));
        Assert.Equal((expected.ContentId, expected.SeriesId, expected.ProgressUpdatedAt, expected.Collection),
            (actual.ContentId, actual.SeriesId, actual.ProgressUpdatedAt, actual.Collection));
    }

    internal static Overlays RandomOverlays(CatalogAnswerGenerator answers) =>
        Overlays.Parse(answers.Overlays(BadgeImage), enabled: answers.Pick(true, true, true, true, false));

    private static Dictionary<string, PageRowFocus> RandomRemembered(IReadOnlyList<LandingRow> rows, CatalogAnswerGenerator answers)
    {
        var remembered = new Dictionary<string, PageRowFocus> { ["gone"] = new("x", 3) };
        foreach (var row in rows.Select(landing => landing.Row))
        {
            if (answers.Pick(true, false)) continue;
            remembered[row.Id] = new(answers.Pick(null, "gone", BrowseFocus.ExploreAllKey,
                    Reference.BrowseFocus.CardKey(row, answers.Pick(row.Cards.ToArray()))),
                answers.Pick(0, 1, 6));
        }
        return remembered;
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(3)]
    [InlineData(4)]
    public void RandomLandingsGiveTheSameJsonFocusAndPictures(int seed)
    {
        var rng = new Random(31000 + seed);
        var answers = new CatalogAnswerGenerator(rng);
        var arts = new HashSet<string>();
        for (var i = 0; i < 200; i++)
        {
            var sections = RandomCase(rng, answers);
            var expected = sections.Expected();
            using var page = sections.Open();
            var remembered = RandomRemembered(expected, answers);
            var landing = AssertSameLanding(expected, page, rng.Next(8) == 0 ? null : RandomOverlays(answers), answers.Pick(1, 1.5, 2), remembered);
            using var rows = new LandingRows(page, incomplete: false, digest: null);
            AssertSameAnswers(expected, rows);
            arts.UnionWith(ArtKinds(landing));
            AssertSameFocus(expected, page, rng);
        }
        Assert.Equal(["poster", "title", "title with background"], arts.Order());
    }

    /// <summary>
    /// A wide card without a covering picture carries its logo, over its poster when it has one, else its whole poster;
    /// <paramref name="art"/> names each member's address.
    /// </summary>
    [Theory]
    [InlineData("continue_watching", """ "logo_url": "/l.png?sig=1", "poster_url": "/p.jpg?sig=1" """, "title logo=/l.png?sig=1 background=/p.jpg?sig=1")]
    [InlineData("continue_watching", """ "logo_url": "/l.png" """, "title logo=/l.png")]
    [InlineData("continue_watching", """ "poster_url": "/p.jpg?sig=1" """, "poster key=/p.jpg?sig=1")]
    [InlineData("continue_watching", """ "backdrop_url": "/w.jpg", "logo_url": "/l.png", "poster_url": "/p.jpg" """, null)]
    [InlineData("continue_watching", """ "title": "M" """, null)]
    [InlineData("genre", """ "logo_url": "/l.png" """, null)]
    public void OnlyAWideCardWithoutACoveringPictureCarriesOtherArt(string type, string fields, string? art)
    {
        var sections = new SectionsCase(Section(type, """{"content_id": "m", "type": "movie",""" + fields + "}"));
        using var page = sections.Open();
        var card = AssertSameLanding(sections.Expected(), page, null).GetProperty("rows")[0].GetProperty("cards")[0];
        if (art is null)
        {
            Assert.False(card.TryGetProperty("art", out _));
            return;
        }
        Assert.Equal(JsonValueKind.Null, card.GetProperty("picture").ValueKind);
        var parts = art.Split(' ');
        var expected = parts.Skip(1).Select(part => part.Split('=', 2))
            .ToDictionary(part => part[0], part => ArtworkIdentity.Of(Feed().Resolve(part[1])!));
        expected["kind"] = parts[0];
        Assert.Equal(expected, card.GetProperty("art").EnumerateObject().ToDictionary(member => member.Name, member => member.Value.GetString()!));
    }

    [Fact]
    public void RandomDiscoverAnswersGiveTheSameLanding()
    {
        var rng = new Random(32000);
        var answers = new CatalogAnswerGenerator(rng);
        for (var i = 0; i < 150; i++)
        {
            var json = answers.Discover();
            var expected = ExpectedDiscover(json);
            using var page = BaleCorePage.OpenDiscover(System.Text.Encoding.UTF8.GetBytes(json), new(Server));
            var remembered = RandomRemembered(expected, answers);
            AssertSameLanding(expected, page, RandomOverlays(answers), remembered: remembered);
            using var rows = new LandingRows(page, incomplete: false, digest: null);
            AssertSameAnswers(expected, rows);
            AssertSameFocus(expected, page, rng);
        }
    }

    /// <summary>Every preset with accents from the server's values and the profile's, on poster and wide rows.</summary>
    [Theory]
    [InlineData("minimal")]
    [InlineData("classic")]
    [InlineData("vibrant")]
    [InlineData("pill")]
    [InlineData("square")]
    [InlineData("plate")]
    [InlineData("band")]
    public void EveryPresetDrawsTheSameBadges(string preset)
    {
        const string Items = """
            {"content_id": "m", "type": "movie", "title": "M", "poster_url": "/m.jpg", "backdrop_url": "/w.jpg", "year": 2024, "runtime": 100,
             "rating_imdb": 7.6, "rating_tmdb": 7, "rating_rt_critic": 91, "original_language": "ja", "content_rating": "PG",
             "availability": {"have": 2, "total": 5}, "overlay_summary": {"resolution": "2160p", "hdr": "DV", "audio": "Atmos", "release_type": "WEB-DL"}},
            {"content_id": "n", "type": "movie", "title": "N", "availability": {"have": 5, "total": 5}}
            """;
        var sections = new SectionsCase("{\"sections\": [" + string.Join(",", new[] { "genre", "continue_watching" }.Select(type =>
            $$"""{"id": "{{type}}", "title": "Row", "section_type": "{{type}}", "items": [{{Items}}]}""")) + "]}");
        var expected = sections.Expected();
        using var page = sections.Open();
        foreach (var style in new[]
        {
            "null", "{}", """{"size": 1.5, "shape": "pill", "borderWidth": 2, "fontWeight": "extrabold", "uppercase": true}""",
            """{"background": "#ffffffff", "shape": "square", "uppercase": false}""", """{"background": "#10203040", "borderColor": "#ff000080"}""",
            """{"background": "#f59e0bff", "textColor": "#123456"}""", """{"background": "#0000007f"}""", """{"background": "#00000080", "shape": "rounded"}""",
        })
        {
            foreach (var accent in new[] { "", ""","accentColor": "#e50914" """, ""","accentColor": "#101010", "image": "REF" """.Replace("REF", BadgeImage) })
            {
                var items = string.Join(",", new[] { "resolution", "hdr", "year", "rating_imdb", "rating_rt", "availability", "original_language", "content_rating" }
                    .Select(id => $$"""  "{{id}}": {"enabled": true{{accent}}}"""));
                var overlays = Overlays.Parse($$"""{"version": 2, "preset": "{{preset}}", "style": {{style}}, "items": { {{items}} } }""");
                Assert.Equal(preset, overlays.Preferences.Preset.ToString().ToLowerInvariant());
                AssertSameLanding(expected, page, overlays);
            }
        }
    }

    [Fact]
    public void ALanguageWithoutANameShowsItsCode()
    {
        var sections = new SectionsCase(Section("genre", """{"content_id": "m", "original_language": "ja"}"""));
        using var page = sections.Open();
        var overlays = Overlays.Parse("""{"version": 2, "preset": "pill", "style": {"uppercase": false}, "items": {"original_language": {"enabled": true}}}""");
        string Badge(Dictionary<string, string> names)
        {
            using var landing = page.Landing(new(overlays.Dto, 200, 300, 1, new Dictionary<string, PageRowFocus>(), names));
            return JsonNode.Parse(landing.Span)!["rows"]![0]!["cards"]![0]!["badges"]![0]!["text"]!.GetValue<string>();
        }
        Assert.Equal("ja", Badge([]));
        Assert.Equal("Japanese", Badge(new() { ["ja"] = "Japanese" }));
    }
}
