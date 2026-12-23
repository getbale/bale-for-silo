using System.Text;
using System.Text.Json;
using Bale.Core.Detail;

namespace Bale.Core.Browse;

/// <summary>A score box on the landing hero's metadata line, as bale_ui.dll draws it (colours 0xAARRGGBB).</summary>
/// <param name="InkTo">The score's ink at its right end (RatingBoxView's two-tone gradient); <paramref name="Ink"/> when plain.</param>
public sealed record RustLandingRating(string Text, string? Sample, uint Fill, uint Ink, uint Outline, uint InkTo);

/// <summary>What the Rust landing's hero shows for a card (ui-pages.md B.1).</summary>
/// <param name="Metadata">The metadata line's text, then with one genre fewer each, down to the first.</param>
/// <param name="Subtitle">The title's second part (DetailTitle.Split), on its own smaller line under it; empty if none.</param>
public sealed record RustLandingHero(string Title, string? Logo, string? Backdrop, IReadOnlyList<string> Metadata,
    IReadOnlyList<RustLandingRating> Ratings, string Synopsis, string Details, string Subtitle = "", string Credit = "")
{
    /// <summary>A failed action's message, last on the details line in Destructive; empty if none.</summary>
    public string Alert { get; init; } = string.Empty;

    /// <summary>
    /// A title page's hero with a failed action's message (empty: none) in the details line's place: the playback parts
    /// leave it no room (ui-pages B.2 item 4).
    /// </summary>
    public RustLandingHero WithAlert(string alert) =>
        alert.Length == 0 ? this : this with { Details = string.Empty, Credit = string.Empty, Alert = alert };
}

/// <summary>One card of a landing row that C# fills (Requests).</summary>
public sealed record RustLandingCard(RustGridItem Item, RustLandingHero Hero);

public sealed record RustLandingRow(string Title, IReadOnlyList<RustLandingCard> Cards, int Column = 0, int Slot = 0);

/// <summary>
/// What C# still gives bale_ui.dll's landing page (native/bale-ui-ffi): the hero as CompactHeroLayer.ShowLanding shows it,
/// and the poster rows of Requests (`bale_ui_landing_set_rows`). Home, For You and Recommended get their rows from Rust
/// (<see cref="LandingRows"/>). Picture keys are the artwork URLs themselves, so the host maps each key straight back to
/// what it downloads.
/// </summary>
public static class RustLandingItems
{
    /// <summary>A poster card's face as the XAML card showed it: progress when started, the watch-status corner.</summary>
    public static RustGridItem Item(MediaCard card, IReadOnlyList<RustGridBadge> badges) => new(
        card.ContentId, card.Title, card.Title, card.ImageUrl?.ToString(),
        card.Progress is > 0 ? Math.Min(1, card.Progress.Value) : null, card.Flags.Played,
        !card.Flags.Played && card.EpisodesLeft is > 0 ? card.EpisodesLeft : null, badges);

    /// <summary>
    /// The hero as CompactHeroLayer.ShowLanding shows it, before the title's detail has loaded: the card's own facts and
    /// scores; <see cref="Enriched"/> adds the detail's.
    /// </summary>
    public static RustLandingHero Hero(MediaCard card)
    {
        var (title, subtitle) = DetailTitle.Split(card.Title);
        return new(
            title.ToUpperInvariant(),
            card.LogoUrl?.ToString(),
            card.BackdropUrl?.ToString(),
            MetadataTexts(card.CompactMetadata),
            Ratings(card.CompactMetadata),
            (card.Type == "episode" ? HeroMetadata.EpisodeSynopsis(card.EpisodeTitle, card.Overview) : card.Overview) ?? string.Empty,
            DetailsLine.Landing(null, card.OverlayResolution, card.OverlayAudioChannels),
            subtitle?.ToUpperInvariant() ?? string.Empty);
    }

    /// <summary>CompactHeroLayer.EnrichLanding: the title's own ratings and credit (an episode's series credit).</summary>
    public static RustLandingHero Enriched(MediaCard card, ItemDetail detail, ItemDetail? parent = null)
    {
        var metadata = detail.Type == "episode" ? HeroMetadata.FromEpisode(detail, parent, useSeriesRatings: false) : null;
        metadata ??= card.CompactMetadata;
        if (metadata is not null) metadata = metadata with { Ratings = detail.Ratings };
        var credit = parent is null ? detail.CreditLine : parent.CreditLine;
        return Hero(card) with
        {
            Metadata = MetadataTexts(metadata),
            Ratings = Ratings(metadata),
            Details = DetailsLine.Landing(credit, card.OverlayResolution, card.OverlayAudioChannels),
            Credit = CreditPart(credit),
        };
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

    /// <summary>
    /// `{"badge_style": ..., "rows": [...]}`, as `bale_ui_landing_set_rows` reads it: rows of posters.
    /// </summary>
    public static string Json(IEnumerable<RustLandingRow> rows, CardOverlayMetrics? metrics, CardOverlayPreset preset,
        Func<string, string>? pictureKey = null)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            RustGridItems.WriteStyle(json, metrics, preset);
            json.WriteStartArray("rows");
            foreach (var row in rows)
            {
                json.WriteStartObject();
                json.WriteString("title", row.Title);
                json.WriteNumber("column", row.Column);
                json.WriteNumber("slot", row.Slot);
                json.WriteString("shape", "poster");
                json.WriteStartArray("cards");
                foreach (var card in row.Cards)
                {
                    json.WriteStartObject();
                    RustGridItems.WriteItem(json, card.Item, pictureKey);
                    json.WritePropertyName("hero");
                    WriteHero(json, card.Hero, pictureKey);
                    json.WriteEndObject();
                }
                json.WriteEndArray();
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>`{"id", "metadata", "ratings", "details"}`, as `bale_ui_landing_set_hero` reads it.</summary>
    public static string HeroJson(string id, RustLandingHero hero, bool includeLogo = false)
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
            if (includeLogo) json.WriteString("logo", hero.Logo);
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    internal static void WriteHero(Utf8JsonWriter json, RustLandingHero hero, Func<string, string>? pictureKey = null)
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

    /// <summary>The details line's credit part as DetailsLine.Format puts it first, or empty when it has none.</summary>
    public static string CreditPart(string? credit) => string.IsNullOrWhiteSpace(credit) ? string.Empty : credit;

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
