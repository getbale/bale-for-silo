// The C# originals of a landing page's rows, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: BrowseFeed.ToRowsAsync, ToRow and LandscapeArtwork, WideCardArtwork.SpoilerArtwork and CollectionRows.
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Settings;
using static Bale.Core.Tests.Reference.CalendarArtwork;

namespace Bale.Core.Tests.Reference;

/// <summary>A card in its row's shape: a poster card, or a wide one with its art.</summary>
internal sealed record LandingCard(MediaCard Card, CardArt? Art = null);

internal sealed record SpoilerArtwork(Uri Still, CardArt? Fallback, bool BackdropUsesStill)
{
    public CardArt? Select(bool started) => started ? new CardArt(Still, ArtKind.Still) : Fallback;

    // The marquee keeps the series backdrop when it has one. A poster/logo fallback is only for the tile.
    public Uri? SelectBackdrop(Uri? backdrop, bool started) => BackdropUsesStill ? started ? Still : null : backdrop;

    public static Uri? ImageUrl(CardArt? art) => art is { Kind: ArtKind.Still or ArtKind.Wide } image ? image.Url : null;
}

/// <summary>A row with its cards' art; <see cref="Row"/> is the row as the pages held it.</summary>
internal sealed record LandingRow(MediaRow Shell, IReadOnlyList<LandingCard> Cards)
{
    public MediaRow Row => Shell with { Cards = Cards.Select(card => card.Card).ToList() };

    public static LandingRow Of(MediaRow row) => new(row, row.Cards.Select(card => new LandingCard(card)).ToList());
}

internal static class LandingRowsReference
{
    /// <summary>The rows of Home (without <paramref name="libraryId"/>) or of a library.</summary>
    public static IReadOnlyList<LandingRow> ToRows(BrowseFeed feed, IReadOnlyList<Section> sections, IReadOnlySet<string>? shownLibraryIds,
        string? libraryId, bool showTitleArt = true, EpisodeImagePreference episodeImages = EpisodeImagePreference.Unknown) => sections
        .Select(section => IsCollectionRow(section) ? ToCollectionRow(feed, section, shownLibraryIds, home: libraryId is null)
            : section.Items is { Count: > 0 } ? ToRow(feed, section, libraryId, showTitleArt, episodeImages) : null)
        .OfType<LandingRow>()
        .ToList();

    public static LandingRow ToRow(BrowseFeed feed, Section section, string? libraryId, bool showTitleArt = true,
        EpisodeImagePreference episodeImages = EpisodeImagePreference.Unknown)
    {
        // Servers without section_item_limit_max send whole sections; long rows cost memory on a console.
        var items = section.Items!.Take(MediaRow.CardsPerRow).ToList();
        var shape = IsProgressRow(section, items) ? CardShape.Landscape : CardShape.Poster;
        return new(new MediaRow(section.Id ?? string.Empty, section.Title ?? string.Empty, section.SectionType ?? string.Empty,
            section.Featured == true, shape, [])
        {
            ExploreSource = string.IsNullOrWhiteSpace(section.Id) ? null : new SectionBrowseSource(section.Id, section.Title ?? string.Empty, libraryId),
            OpensIn = libraryId,
            TotalCount = section.TotalCount ?? 0,
            ItemLimit = section.ItemLimit ?? 0,
        }, items.Select(item => shape == CardShape.Landscape ? ToWideCard(feed, item, showTitleArt, episodeImages) : new(feed.ToCard(item))).ToList());
    }

    /// <summary>Continue Watching / Next Up: the server marks their cards with item_source.</summary>
    public static bool IsProgressRow(Section section, IReadOnlyCollection<CatalogItem> items) =>
        items.Any(item => !string.IsNullOrEmpty(item.ItemSource))
        || new[] { "continue", "in_progress", "next_up", "up_next" }
            .Any(name => (section.SectionType ?? string.Empty).Contains(name, StringComparison.OrdinalIgnoreCase));

    private static LandingCard ToWideCard(BrowseFeed feed, CatalogItem item, bool showTitleArt, EpisodeImagePreference episodeImages)
    {
        var card = feed.ToCard(item);
        var backdrop = card.BackdropUrl;
        var art = LandscapeArtwork(feed, item, item.Type == "episode", showTitleArt, episodeImages, backdrop, out var spoiler);
        if (spoiler is not null) backdrop = spoiler.SelectBackdrop(backdrop, started: art?.Kind == ArtKind.Still);
        return new(card with { ImageUrl = SpoilerArtwork.ImageUrl(art), BackdropUrl = backdrop }, art);
    }

    private static CardArt? LandscapeArtwork(BrowseFeed feed, CatalogItem item, bool isEpisode, bool showTitleArt,
        EpisodeImagePreference episodeImages, Uri? marqueeBackdrop, out SpoilerArtwork? spoilerArtwork)
    {
        spoilerArtwork = null;
        var backdrop = feed.Resolve(item.BackdropUrl);
        var seriesBackdrop = isEpisode ? feed.Resolve(item.SeriesBackdropUrl) : null;
        var isStill = isEpisode && item.BackdropIsEpisodeStill != false
            && (item.BackdropIsEpisodeStill == true || backdrop != seriesBackdrop);
        var still = isStill ? backdrop : null;
        var wide = isStill ? seriesBackdrop : backdrop ?? seriesBackdrop;
        if (still is not null && episodeImages != EpisodeImagePreference.HideUnwatched)
            return WideCardArtwork.Title(still, wide, null, null, showTitleArt);
        if (still == wide) wide = null;

        var fallback = Fallback();
        if (still is null) return fallback;

        spoilerArtwork = new(still, fallback, BackdropUsesStill: marqueeBackdrop == still);
        var started = CalendarArtwork.Started(item.UserState?.Played, item.ItemSource == "in_progress" ? true : null, item.PositionSeconds);
        return spoilerArtwork.Select(started == true);

        CardArt? Fallback()
        {
            if (wide is not null) return WideCardArtwork.Title(null, wide, null, null, showTitleArt);

            var poster = isEpisode ? feed.Resolve(item.SeriesPosterUrl) : null;
            if (!isEpisode || item.PosterIsEpisodeStill != true) poster ??= feed.Resolve(item.PosterUrl);
            return WideCardArtwork.Title(null, null, showTitleArt ? feed.Resolve(item.LogoUrl) : null, poster, showTitleArt);
        }
    }

    public static bool IsCollectionRow(Section section) => section.SectionType == CollectionRowsReference.SectionType;

    /// <summary>
    /// decodeSectionV2: the cards this client can open (a known source, and a library for a server
    /// collection), in the row's order, one per source and id.
    /// </summary>
    public static IReadOnlyList<SectionCollectionCard> OpenableCards(Section section) => (section.Collections ?? [])
        .Where(CollectionRowsReference.IsOpenable)
        .DistinctBy(CollectionRowsReference.RowKey)
        .ToList();

    /// <summary>
    /// TvHomeSections.withTvShownCollections: Home keeps a server collection only when its library is one TV
    /// shows the profile (never an ebook library); null means not known yet, which holds every server card
    /// back. Personal collections always stay.
    /// </summary>
    private static IReadOnlyList<SectionCollectionCard> ShownOnHome(IReadOnlyList<SectionCollectionCard> cards, IReadOnlySet<string>? shownLibraryIds) =>
        cards.Where(card => card.Source == SectionCollectionCard_source.User
            || (shownLibraryIds is not null && CollectionRowsReference.LibraryId(card) is { } library && shownLibraryIds.Contains(library))).ToList();

    /// <summary>
    /// A row of collections, or null when it has no card to show: every card (never capped to the 20-card row limit), no
    /// Explore all, and never the hero, so a featured flag is ignored. No landing shows the captions, so they are not made.
    /// </summary>
    public static LandingRow? ToCollectionRow(BrowseFeed feed, Section section, IReadOnlySet<string>? shownLibraryIds, bool home)
    {
        var cards = OpenableCards(section);
        if (home) cards = ShownOnHome(cards, shownLibraryIds);
        return cards.Count == 0 ? null : LandingRow.Of(new MediaRow(section.Id ?? string.Empty, section.Title ?? string.Empty,
            CollectionRowsReference.SectionType, false, CardShape.Poster,
            cards.Select(card => CollectionRowsReference.ToCard(card, feed.Resolve)).ToList()));
    }
}
