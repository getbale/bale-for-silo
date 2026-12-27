using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using MediaCard = Bale.Core.Tests.Reference.MediaCard;

namespace Bale.Core.Tests;

// The badges on a card, and what compares two JSON texts.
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
            return new(CardOverlayCalls.Read(effective, config), BaleCoreCardOverlay.FromResponses(effective, config));
        }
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

    internal static Overlays RandomOverlays(CatalogAnswerGenerator answers) =>
        Overlays.Parse(answers.Overlays(BadgeImage), enabled: answers.Pick(true, true, true, true, false));

    [Fact]
    public void ALanguageWithoutANameShowsItsCode()
    {
        var overlays = Overlays.Parse("""{"version": 2, "preset": "pill", "style": {"uppercase": false}, "items": {"original_language": {"enabled": true}}}""");
        string Badge(string language)
        {
            var sections = new SectionsCase(Section("genre", $$"""{"content_id": "m", "original_language": "{{language}}"}"""));
            using var page = sections.Open();
            using var grid = page.Grid(new(0, null, overlays.Dto, 200, 1));
            return JsonNode.Parse(grid.Span)!["items"]![0]!["badges"]![0]!["text"]!.GetValue<string>();
        }
        Assert.Equal("xx", Badge("xx"));
        Assert.Equal("Japanese", Badge("ja"));
    }
}
