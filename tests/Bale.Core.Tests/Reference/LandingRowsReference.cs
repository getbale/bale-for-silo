// The C# originals of a landing page's rows, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: BrowseFeed.ToRowsAsync, ToRow and LandscapeArtwork, WideCardArtwork.SpoilerArtwork, MediaCard.WithPlayed,
// CollectionRows, LibraryRecommendedRows and HomeCardDismissal.Remove.
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Settings;
using static Bale.Core.Tests.Reference.CalendarArtwork;

namespace Bale.Core.Tests.Reference;

/// <summary>A card in its row's shape: a poster card, or a wide one with its art.</summary>
/// <param name="Spoiler">Both choices of a protected episode, so a watched toggle can update the card in place.</param>
internal sealed record LandingCard(MediaCard Card, CardArt? Art = null, SpoilerArtwork? Spoiler = null)
{
    /// <summary>Both watched and unwatched clear resume progress (CatalogModels.withWatched).</summary>
    public LandingCard WithPlayed(bool played)
    {
        var card = Card with { Flags = Card.Flags with { Played = played }, PositionSeconds = 0, Progress = null };
        if (Spoiler is null) return this with { Card = card };
        // After either toggle there is no resume progress, so only the played flag can reveal the still.
        var art = Spoiler.Select(started: played);
        return this with
        {
            Art = art,
            Card = card with { ImageUrl = SpoilerArtwork.ImageUrl(art), BackdropUrl = Spoiler.SelectBackdrop(card.BackdropUrl, started: played) },
        };
    }
}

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
        || CardMenu.IsProgressRow(section.SectionType ?? string.Empty);

    private static LandingCard ToWideCard(BrowseFeed feed, CatalogItem item, bool showTitleArt, EpisodeImagePreference episodeImages)
    {
        var card = feed.ToCard(item);
        var backdrop = card.BackdropUrl;
        var art = LandscapeArtwork(feed, item, item.Type == "episode", showTitleArt, episodeImages, backdrop, out var spoiler);
        if (spoiler is not null) backdrop = spoiler.SelectBackdrop(backdrop, started: art?.Kind == ArtKind.Still);
        return new(card with { ImageUrl = SpoilerArtwork.ImageUrl(art), BackdropUrl = backdrop }, art, spoiler);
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

    /// <summary>TvLibraryDetailScreen.RecommendedTab and LibraryMediaScope.kt: no featured rows, scoped cards.</summary>
    public static IReadOnlyList<LandingRow> Recommended(IReadOnlyList<LandingRow> rows, string? mediaScope) => rows
        .Where(row => !row.Shell.Featured)
        // A row of collections keeps its cards: they name no media type (LibraryMediaScope.kt).
        .Select(row => row.Shell.IsCollectionRow ? row : new(row.Shell with
        {
            ExploreSource = row.Shell.ExploreSource is { } source ? source with { MediaScope = mediaScope } : null,
        }, row.Cards.Where(card => Matches(card.Card.Type, mediaScope)).ToList()))
        .Where(row => row.Cards.Count > 0)
        .ToList();

    private static bool Matches(string type, string? scope) => scope switch
    {
        "movie" => type.Trim().ToLowerInvariant() is "movie" or "movies" or "film",
        "series" => type.Trim().ToLowerInvariant() is "series" or "show" or "shows" or "tv" or "episode",
        _ => BrowseFeed.IsVisibleTvType(type, showAudiobooks: true),
    };

    /// <summary>HomeCardDismissal.Remove.</summary>
    public static IReadOnlyList<LandingRow> Remove(IReadOnlyList<LandingRow> rows, MediaCard dismissed)
    {
        // HomeViewModel only publishes a dismissal while the observed target/anchor is still current.
        if (HomeCardDismissal.For(dismissed) is null
            || !rows.Where(row => CardMenu.IsProgressRow(row.Shell.SectionType)).SelectMany(row => row.Cards).Any(card => MatchesAnchor(card.Card)))
        {
            return rows;
        }

        var series = dismissed.Type.Trim().ToLowerInvariant() switch
        {
            "series" => dismissed.ContentId,
            "episode" or "episodes" => dismissed.SeriesId,
            _ => null,
        };
        return rows.Select(row =>
        {
            if (!CardMenu.IsProgressRow(row.Shell.SectionType)) return row;
            var cards = row.Cards.Where(card => !Matches(card.Card)).ToList();
            // Android d1c36e7be: only a row that held its whole list lowers its count, so it gains no Explore all
            // before the re-read, and a row cut at 20 does not turn whole at 19.
            return new LandingRow(row.Shell with { TotalCount = row.Row.ShowsWholeList ? cards.Count : row.Shell.TotalCount }, cards);
        }).Where(row => row.Cards.Count > 0).ToList();

        bool MatchesAnchor(MediaCard card) => card.ContentId == dismissed.ContentId && (dismissed.ProgressUpdatedAt is not null
            ? card.ProgressUpdatedAt == dismissed.ProgressUpdatedAt : card.SeriesId == dismissed.SeriesId);

        bool Matches(MediaCard card) => MatchesAnchor(card)
            || (!string.IsNullOrWhiteSpace(series) && (card.ContentId == series || card.SeriesId == series));
    }
}
