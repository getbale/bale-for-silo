using System.Text;
using System.Text.Json;
using Bale.Core.Detail;

namespace Bale.Core.Browse;

/// <summary>A score box on the landing hero's metadata line, as bale_ui.dll draws it (colours 0xAARRGGBB).</summary>
/// <param name="InkTo">The score's ink at its right end (RatingBoxView's two-tone gradient); <paramref name="Ink"/> when plain.</param>
public sealed record RustLandingRating(string Text, string? Sample, uint Fill, uint Ink, uint Outline, uint InkTo);

/// <summary>The parts of a landing's hero that its title's detail completes (ui-pages.md B.1).</summary>
/// <param name="Metadata">The metadata line's text, then with one genre fewer each, down to the first.</param>
/// <param name="Credit">The credit <paramref name="Details"/> starts with, which gives way to its other parts; empty if none.</param>
public sealed record LandingHeroDetail(IReadOnlyList<string> Metadata, IReadOnlyList<RustLandingRating> Ratings, string Details, string Credit);

/// <summary>
/// What C# still gives a landing of bale_ui.dll (native/bale-ui-ffi): what its hero learns from the title's detail
/// (`bale_ui_landing_set_hero`). The rows, and the hero before that, are Rust's (<see cref="LandingRows"/>).
/// </summary>
public static class RustLandingItems
{
    /// <summary>CompactHeroLayer.EnrichLanding: the title's own ratings and credit (an episode's series credit).</summary>
    public static LandingHeroDetail Enriched(MediaCard card, ItemDetail detail, ItemDetail? parent = null)
    {
        var metadata = detail.Type == "episode" ? HeroMetadata.FromEpisode(detail, parent, useSeriesRatings: false) : null;
        metadata ??= card.CompactMetadata;
        if (metadata is not null) metadata = metadata with { Ratings = detail.Ratings };
        var credit = parent is null ? detail.CreditLine : parent.CreditLine;
        return new(MetadataTexts(metadata), Ratings(metadata),
            DetailsLine.Landing(credit, card.OverlayResolution, card.OverlayAudioChannels), CreditPart(credit));
    }

    /// <summary>TitleBlock.SetMetadata's choices as texts: all genres, then one fewer each, down to the first.</summary>
    public static IReadOnlyList<string> MetadataTexts(HeroMetadata? metadata)
    {
        if (metadata is null) return Array.Empty<string>();
        var genres = Math.Max(0, metadata.Trailing.Count - 1);
        var texts = new List<string> { LayoutV2Editorial.Metadata(metadata) };
        for (var count = genres - 1; count >= 1; count--) texts.Add(LayoutV2Editorial.Metadata(metadata, count));
        return texts;
    }

    public static IReadOnlyList<RustLandingRating> Ratings(HeroMetadata? metadata) => LayoutV2Editorial.RatingBoxes(metadata)
        .Select(box => new RustLandingRating(box.Text, box.WidthSample, box.Colors.Fill, box.Colors.Ink,
            WithAlpha(box.Colors.Outline, box.Colors.OutlineOpacity), box.Colors.InkTo))
        .ToList();

    private static uint WithAlpha(uint color, double opacity) =>
        (uint)Math.Round(Math.Clamp(opacity, 0, 1) * ((color >> 24) & 0xFF)) << 24 | (color & 0x00FF_FFFF);

    /// <summary>`{"id", "metadata", "ratings", "details", "credit"}`, as `bale_ui_landing_set_hero` reads it.</summary>
    public static string HeroJson(string id, LandingHeroDetail hero)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("id", id);
            WriteTexts(json, "metadata", hero.Metadata);
            WriteRatings(json, hero.Ratings);
            json.WriteString("details", hero.Details);
            json.WriteString("credit", hero.Credit);
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>The details line's credit part as DetailsLine.Landing puts it first, or empty when it has none.</summary>
    public static string CreditPart(string? credit) => string.IsNullOrWhiteSpace(credit) ? string.Empty : credit;

    internal static void WriteTexts(Utf8JsonWriter json, string name, IReadOnlyList<string> texts)
    {
        json.WriteStartArray(name);
        foreach (var text in texts) json.WriteStringValue(text);
        json.WriteEndArray();
    }

    internal static void WriteRatings(Utf8JsonWriter json, IReadOnlyList<RustLandingRating> ratings)
    {
        json.WriteStartArray("ratings");
        foreach (var rating in ratings)
        {
            json.WriteStartObject();
            json.WriteString("text", rating.Text);
            if (rating.Sample is { } sample) json.WriteString("sample", sample);
            else json.WriteNull("sample");
            json.WriteNumber("fill", rating.Fill);
            json.WriteNumber("ink", rating.Ink);
            json.WriteNumber("ink_to", rating.InkTo);
            json.WriteNumber("outline", rating.Outline);
            json.WriteEndObject();
        }
        json.WriteEndArray();
    }
}
