// The C# originals of the hero that a landing and a title's page draw, before the Rust port (docs/rust-port.md, "Page data"),
// for differential tests only: RustLandingItems.MetadataTexts, Ratings, CreditPart and WriteHero.
using System.Text.Json;
using Bale.Core.Detail;

namespace Bale.Core.Tests.Reference;

/// <summary>A score box on the landing hero's metadata line, as bale-ui draws it (colours 0xAARRGGBB).</summary>
/// <param name="InkTo">The score's ink at its right end (RatingBoxView's two-tone gradient); <paramref name="Ink"/> when plain.</param>
internal sealed record RustLandingRating(string Text, string? Sample, uint Fill, uint Ink, uint Outline, uint InkTo);

/// <summary>What a hero shows (ui-pages.md B.1).</summary>
/// <param name="Metadata">The metadata line's text, then with one genre fewer each, down to the first.</param>
/// <param name="Subtitle">The title's second part (DetailTitle.Split), on its own smaller line under it; empty if none.</param>
internal sealed record RustLandingHero(string Title, string? Logo, string? Backdrop, IReadOnlyList<string> Metadata,
    IReadOnlyList<RustLandingRating> Ratings, string Synopsis, string Details, string Subtitle = "", string Credit = "")
{
    /// <summary>A failed action's message, last on the details line in Destructive; empty if none.</summary>
    public string Alert { get; init; } = string.Empty;
}

internal static class RustLandingItemsReference
{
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

    /// <summary>The details line's credit part as DetailsLine.Landing puts it first, or empty when it has none.</summary>
    public static string CreditPart(string? credit) => string.IsNullOrWhiteSpace(credit) ? string.Empty : credit;

    /// <summary>HeroMetadata.EpisodeSynopsis.</summary>
    public static string EpisodeSynopsis(string? title, string? overview) =>
        string.Join(" · ", new[] { title?.Trim(), overview?.Trim() }.Where(part => !string.IsNullOrEmpty(part)));

    /// <summary>`"hero": {...}`: the object of a hero, on a landing's cards and a page's top.</summary>
    public static void WriteHero(Utf8JsonWriter json, RustLandingHero hero, Func<string, string>? pictureKey = null)
    {
        json.WriteStartObject();
        json.WriteString("title", hero.Title);
        json.WriteString("subtitle", hero.Subtitle);
        if (hero.Logo is { } logo) json.WriteString("logo", pictureKey?.Invoke(logo) ?? logo);
        else json.WriteNull("logo");
        if (hero.Backdrop is { } backdrop) json.WriteString("backdrop", pictureKey?.Invoke(backdrop) ?? backdrop);
        else json.WriteNull("backdrop");
        WriteTexts(json, "metadata", hero.Metadata);
        WriteRatings(json, hero.Ratings);
        json.WriteString("synopsis", hero.Synopsis);
        json.WriteString("details", hero.Details);
        json.WriteString("credit", hero.Credit);
        if (hero.Alert.Length > 0) json.WriteString("alert", hero.Alert);
        json.WriteEndObject();
    }

    private static void WriteTexts(Utf8JsonWriter json, string name, IReadOnlyList<string> texts)
    {
        json.WriteStartArray(name);
        foreach (var text in texts) json.WriteStringValue(text);
        json.WriteEndArray();
    }

    private static void WriteRatings(Utf8JsonWriter json, IReadOnlyList<RustLandingRating> ratings)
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
