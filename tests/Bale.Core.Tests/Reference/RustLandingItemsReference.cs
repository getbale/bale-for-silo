// The C# originals of what the landing page made of its rows, before the Rust port (docs/rust-port.md, "Page data"), for
// differential tests only: RustLandingItems.Hero, WriteHero, HeroJson with a logo, Row, Json with wide rows and art, Focus and
// Target.
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests.Reference;

/// <summary>What a hero shows (ui-pages.md B.1).</summary>
/// <param name="Metadata">The metadata line's text, then with one genre fewer each, down to the first.</param>
/// <param name="Subtitle">The title's second part (DetailTitle.Split), on its own smaller line under it; empty if none.</param>
internal sealed record RustLandingHero(string Title, string? Logo, string? Backdrop, IReadOnlyList<string> Metadata,
    IReadOnlyList<RustLandingRating> Ratings, string Synopsis, string Details, string Subtitle = "", string Credit = "")
{
    /// <summary>A failed action's message, last on the details line in Destructive; empty if none.</summary>
    public string Alert { get; init; } = string.Empty;
}

/// <param name="Explore">The row's Explore all end card.</param>
/// <param name="Art">A wide card's logo or whole poster, when it has no covering picture.</param>
internal sealed record LandingFace(RustGridItem Item, bool Explore, RustLandingHero Hero, CalendarArtwork.CardArt? Art = null);

internal sealed record LandingFaceRow(string Title, bool Wide, IReadOnlyList<LandingFace> Cards, int Column = 0, int Slot = 0);

internal static class RustLandingItemsReference
{
    /// <summary>
    /// The hero as CompactHeroLayer.ShowLanding shows it, before the title's detail has loaded: the card's own facts and
    /// scores.
    /// </summary>
    public static RustLandingHero Hero(MediaCard card)
    {
        var (title, subtitle) = DetailTitle.Split(card.Title);
        return new(
            title.ToUpperInvariant(),
            card.LogoUrl?.ToString(),
            card.BackdropUrl?.ToString(),
            RustLandingItems.MetadataTexts(card.CompactMetadata),
            RustLandingItems.Ratings(card.CompactMetadata),
            (card.Type == "episode" ? EpisodeSynopsis(card.EpisodeTitle, card.Overview) : card.Overview) ?? string.Empty,
            DetailsLine.Landing(null, card.OverlayResolution, card.OverlayAudioChannels),
            subtitle?.ToUpperInvariant() ?? string.Empty);
    }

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
        RustLandingItems.WriteTexts(json, "metadata", hero.Metadata);
        RustLandingItems.WriteRatings(json, hero.Ratings);
        json.WriteString("synopsis", hero.Synopsis);
        json.WriteString("details", hero.Details);
        json.WriteString("credit", hero.Credit);
        if (hero.Alert.Length > 0) json.WriteString("alert", hero.Alert);
        json.WriteEndObject();
    }

    /// <summary>
    /// `{"id", "metadata", "ratings", "details", "credit", "logo"}`, as `bale_ui_landing_set_hero` reads what a request's
    /// title learned later.
    /// </summary>
    public static string HeroJson(string id, RustLandingHero hero)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("id", id);
            RustLandingItems.WriteTexts(json, "metadata", hero.Metadata);
            RustLandingItems.WriteRatings(json, hero.Ratings);
            json.WriteString("details", hero.Details);
            json.WriteString("credit", hero.Credit);
            json.WriteString("logo", hero.Logo);
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>A row as BrowsePage's rail draws it: its cards, then Explore all when the row offers it.</summary>
    public static LandingFaceRow Row(LandingRow landing, Func<MediaCard, IReadOnlyList<RustGridBadge>> badges)
    {
        var row = landing.Row;
        var wide = row.Shape == CardShape.Landscape;
        var cards = landing.Cards.Select(card => new LandingFace(RustGridItemsReference.Item(card.Card, badges(card.Card)), false,
            Hero(card.Card), wide && card.Card.ImageUrl is null ? card.Art : null)).ToList();
        if (row.OffersExploreAll && cards.Count > 0)
        {
            // The end card names no title; the hero keeps the row's last card.
            cards.Add(new(new RustGridItem(Browse.BrowseFocus.ExploreAllKey, "Explore all", "Explore all", null, null,
                false, null, Array.Empty<RustGridBadge>()), true, cards[^1].Hero));
        }
        return new(row.Title, wide, cards);
    }

    /// <summary>
    /// Where focus goes in <paramref name="rows"/>: the remembered card by its row and identity, else the nearest, as
    /// (row, column) of the Rust rows; null for the first card.
    /// </summary>
    public static (int Row, int Column)? Focus(IReadOnlyList<MediaRow> rows, Browse.BrowseReturnTarget? remembered)
    {
        if (remembered is null || rows.Count == 0) return null;
        return BrowseFocus.Resolve(rows, new(remembered.SectionId, remembered.ItemId, remembered.SectionIndex, remembered.ItemIndex))
            is { } position ? (position.SectionIndex, position.ItemIndex) : null;
    }

    /// <summary>The identity BrowseFocus keeps for card <paramref name="column"/> of <paramref name="row"/>.</summary>
    public static Browse.BrowseReturnTarget? Target(IReadOnlyList<MediaRow> rows, int row, int column)
    {
        if (row < 0 || row >= rows.Count || column < 0) return null;
        var section = rows[row];
        var key = column < section.Cards.Count ? BrowseFocus.CardKey(section, section.Cards[column])
            : section.OffersExploreAll && column == section.Cards.Count ? Browse.BrowseFocus.ExploreAllKey : null;
        return key is null ? null : new Browse.BrowseReturnTarget(section.Id, key, row, column);
    }

    /// <summary>
    /// `{"badge_style": ..., "rows": [...]}`, as `bale_ui_landing_set_rows` reads it; a wide row carries its own
    /// `badge_style` when <paramref name="wideMetrics"/> is given (CardOverlayLayer measures wide cards apart).
    /// </summary>
    public static string Json(IEnumerable<LandingFaceRow> rows, CardOverlayMetrics? metrics, CardOverlayPreset preset,
        CardOverlayMetrics? wideMetrics, Func<string, string> pictureKey)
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
    private static void WriteArt(Utf8JsonWriter json, CalendarArtwork.CardArt? cardArt, Func<string, string> pictureKey)
    {
        if (cardArt is not { Kind: CalendarArtwork.ArtKind.Logo or CalendarArtwork.ArtKind.Poster } art) return;
        json.WriteStartObject("art");
        if (art.Kind == CalendarArtwork.ArtKind.Logo)
        {
            json.WriteString("kind", "title");
            json.WriteString("logo", pictureKey(art.Url.ToString()));
            if (art.PosterUrl is { } poster) json.WriteString("background", pictureKey(poster.ToString()));
        }
        else
        {
            json.WriteString("kind", "poster");
            json.WriteString("key", pictureKey(art.Url.ToString()));
        }
        json.WriteEndObject();
    }
}
