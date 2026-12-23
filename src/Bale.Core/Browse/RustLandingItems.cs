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
    /// <summary>A failed action's message, last on the details line in Destructive (Request Detail); empty if none.</summary>
    public string Alert { get; init; } = string.Empty;
}

/// <summary>One card of a Rust landing row: a title card, or the row's Explore all end card.</summary>
public sealed record RustLandingCard(RustGridItem Item, bool Explore, RustLandingHero Hero)
{
    /// <summary>A wide card's logo or whole poster, when it has no covering picture.</summary>
    public CalendarArtwork.CardArt? Art { get; init; }
}

public sealed record RustLandingRow(string Title, bool Wide, IReadOnlyList<RustLandingCard> Cards, int Column = 0, int Slot = 0);

/// <summary>
/// The rows of bale_ui.dll's landing page (native/bale-ui-ffi, `bale_ui_landing_set_rows`; debug switch rust-landing):
/// what BrowsePage's rails and CompactHeroLayer.ShowLanding show of the same <see cref="MediaRow"/>s. Picture keys are
/// the artwork URLs themselves, so the host maps each key straight back to what it downloads.
/// </summary>
public static class RustLandingItems
{
    /// <summary>A row as BrowsePage's rail draws it: its cards, then Explore all when the row offers it.</summary>
    public static RustLandingRow Row(MediaRow row, Func<MediaCard, IReadOnlyList<RustGridBadge>> badges)
    {
        var wide = row.Shape == CardShape.Landscape;
        var cards = row.Cards.Select(card => new RustLandingCard(Item(card, badges(card)), false, Hero(card))
        {
            Art = wide && card.ImageUrl is null ? card.LandscapeArt : null,
        }).ToList();
        if (row.OffersExploreAll && cards.Count > 0)
        {
            // The end card names no title; the hero keeps the row's last card.
            cards.Add(new RustLandingCard(new RustGridItem(BrowseFocus.ExploreAllKey, "Explore all", "Explore all", null, null,
                false, null, Array.Empty<RustGridBadge>()), true, cards[^1].Hero));
        }
        return new(row.Title, wide, cards);
    }

    /// <summary>A card's face: the grid's, with the row shape's art as its picture key.</summary>
    public static RustGridItem Item(MediaCard card, IReadOnlyList<RustGridBadge> badges) =>
        RustGridItems.From(card, badges) with { Picture = card.ImageUrl?.ToString() };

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
    /// Where focus goes in <paramref name="rows"/>: the remembered card by its row and identity, else the nearest
    /// (BrowseFocus.Resolve), as (row, column) of the Rust rows; null for the first card.
    /// </summary>
    public static (int Row, int Column)? Focus(IReadOnlyList<MediaRow> rows, BrowseReturnTarget? remembered)
    {
        if (remembered is null || rows.Count == 0) return null;
        return BrowseFocus.Resolve(rows, remembered) is { } position ? (position.SectionIndex, position.ItemIndex) : null;
    }

    /// <summary>The identity BrowseFocus keeps for card <paramref name="column"/> of <paramref name="row"/>.</summary>
    public static BrowseReturnTarget? Target(IReadOnlyList<MediaRow> rows, int row, int column)
    {
        if (row < 0 || row >= rows.Count || column < 0) return null;
        var section = rows[row];
        var key = column < section.Cards.Count ? BrowseFocus.CardKey(section, section.Cards[column])
            : section.OffersExploreAll && column == section.Cards.Count ? BrowseFocus.ExploreAllKey : null;
        return key is null ? null : new BrowseReturnTarget(section.Id, key, row, column);
    }

    /// <summary>
    /// `{"badge_style": ..., "rows": [...]}`, as `bale_ui_landing_set_rows` reads it; a wide row carries its own
    /// `badge_style` when <paramref name="wideMetrics"/> is given (CardOverlayLayer measures wide cards apart).
    /// </summary>
    public static string Json(IEnumerable<RustLandingRow> rows, CardOverlayMetrics? metrics, CardOverlayPreset preset,
        CardOverlayMetrics? wideMetrics = null, Func<string, string>? pictureKey = null)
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
                json.WriteString("shape", row.Wide ? "wide" : "poster");
                if (row.Wide && wideMetrics is not null) RustGridItems.WriteStyle(json, wideMetrics, preset);
                json.WriteStartArray("cards");
                foreach (var card in row.Cards)
                {
                    json.WriteStartObject();
                    RustGridItems.WriteItem(json, card.Item, pictureKey);
                    WriteArt(json, card.Art, pictureKey);
                    if (card.Explore) json.WriteBoolean("explore", true);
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

    /// <summary>`"art": {"kind": "title", "logo", "background"} | {"kind": "poster", "key"}`; nothing for other art.</summary>
    private static void WriteArt(Utf8JsonWriter json, CalendarArtwork.CardArt? cardArt, Func<string, string>? pictureKey)
    {
        if (cardArt is not { Kind: CalendarArtwork.ArtKind.Logo or CalendarArtwork.ArtKind.Poster } art) return;
        string Key(Uri url) => pictureKey?.Invoke(url.ToString()) ?? url.ToString();
        json.WriteStartObject("art");
        if (art.Kind == CalendarArtwork.ArtKind.Logo)
        {
            json.WriteString("kind", "title");
            json.WriteString("logo", Key(art.Url));
            if (art.PosterUrl is { } poster) json.WriteString("background", Key(poster));
        }
        else
        {
            json.WriteString("kind", "poster");
            json.WriteString("key", Key(art.Url));
        }
        json.WriteEndObject();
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
