using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// TvLibraryDetailScreen.LibraryTab: the same catalog grid as section browsing, with a mutable
/// sort/facet query.
/// </summary>
public sealed class LibraryCatalogSource(string title, LibraryBrowseQuery query, LibraryBrowseFeed library) : ICatalogGridSource
{
    private LibraryBrowseQuery _query = query;
    private LibraryCatalogSource? _personalControls;
    private LibraryBrowseQuery? _resultQuery;
    private bool? _libraryHasItems;
    private long? _total;

    public string Title { get; } = title;

    /// <summary>A collection's is the one it was opened in, also when its query names none: its titles can live in others too.</summary>
    public string? OpensIn { get; private init; } = query.LibraryId;

    public LibraryBrowseQuery Query => _personalControls is { } controls ? _query with { Filter = controls.Query.Filter } : _query;
    public bool? LibraryHasItems => Query == _resultQuery ? _libraryHasItems : null;
    public long? Total => Query == _resultQuery ? _total : null;
    public bool IsPersonal => Query.PersonalList is not null;
    public bool IsCollection => Query.CollectionId is not null;
    // screens/library/TvLibraryDetailScreen.kt LibraryTab's canClearFilters is facet canReset,
    // not merely an active filter count (Match Any without a selected facet is resettable too).
    public bool CanClearErrorFilters => !IsPersonal && !IsCollection && Query.Filter.Facets.CanReset;
    public string? ControlsMediaType { get; private init; } = query.MediaType;
    // TvLibraryDetailScreen / TvLibraryCollectionDetailScreen / TvPersonalScreens Sort panels: the
    // shared list for this source, Rotten Tomatoes gated by the server's shown rating sources, and
    // the active sort always listed.
    public IReadOnlyList<LibrarySortOption> SortOptions => IsPersonal
        ? LibrarySortOption.ForPersonal(library.RatingSources.Shown, Query.Filter.Sort)
        : LibrarySortOption.For(ControlsMediaType, IsCollection, library.RatingSources.Shown, Query.Filter.Sort);
    // screens/library/TvLibraryCollectionDetailScreen.kt has Sort/Filter, but no A–Z rail.
    public bool ShowsAlphabet => !IsPersonal && !IsCollection && Query.Filter.ShowsAlphabet;
    /// <summary>
    /// The empty grid tvOS shows for this source (MediaGridEmptyState). A filter that matches nothing reads as a no-match
    /// on every source; Library Browse alone adds the centred Clear filters button (TVLibraryGridView.swift:273-289) and
    /// tells an empty library from one the filters hid (BrowseEmptyReason.swift:15-25). Only inline Favorites narrows
    /// its copy by Movies / TV Shows (FavoritesView.swift:594-615).
    /// </summary>
    public MediaGridEmptyState EmptyState => (Query.PersonalList, Query.MediaType) switch
    {
        _ when Query.Filter.Facets.ActiveCount > 0 && (IsPersonal || IsCollection) => MediaGridEmptyState.NoMatches,
        ("watchlist", _) => MediaGridEmptyState.Watchlist,
        ("favorites", "movie") => MediaGridEmptyState.FavoriteMovies,
        ("favorites", "series") => MediaGridEmptyState.FavoriteSeries,
        ("favorites", _) => MediaGridEmptyState.Favorites,
        _ when IsCollection => MediaGridEmptyState.Collection,
        _ => LibraryHasItems == false ? MediaGridEmptyState.Library(Query.MediaType) : MediaGridEmptyState.LibraryNoMatches,
    };

    /// <summary>
    /// screens/library/TvLibraryCollectionDetailViewModel.kt: source kind and stored collection order.
    /// <paramref name="controlsMediaType"/> picks only the Sort and Filter vocabulary when there is no
    /// <paramref name="mediaScope"/>: a title page opens a server collection unscoped with its library's type
    /// (TvAppNavigation.kt onOpenCollection, Android cb2c32d8a).
    /// </summary>
    public static LibraryCatalogSource Collection(string libraryId, string? mediaScope, LibraryCollection collection, LibraryBrowseFeed library,
        string? controlsMediaType = null) =>
        // navigation/TvAppNavigation.kt accepts only movie/series route scopes. Audiobook collections
        // keep their native facet/sort vocabulary and TV-visible covers without adding a wire type scope.
        new(collection.Title, new(mediaScope is "movie" or "series" ? libraryId : null,
            mediaScope is "movie" or "series" ? mediaScope : null, new() { Sort = LibrarySortOption.CollectionOrder },
            collection.Id, collection.UserCollection), library)
        {
            ControlsMediaType = mediaScope ?? controlsMediaType,
            OpensIn = libraryId.Length == 0 ? null : libraryId,
        };

    /// <summary>
    /// What a collection's card on a title's page opens (TvAppNavigation.kt onOpenCollection): a personal collection on its own, a
    /// server collection in its library, with that library's type picking the page's Sort and Filter choices as a Home
    /// collection card does. Never scoped to a media type: a collection's titles can live in other libraries.
    /// </summary>
    /// <param name="libraryType">Null when the server doesn't say it.</param>
    public static LibraryCatalogSource FromTitlePage(PageCard card, string? libraryType, LibraryBrowseFeed library)
    {
        var target = card.Collection ?? throw new ArgumentException("Not a collection card.", nameof(card));
        return Collection(target.LibraryId ?? string.Empty, null, target.ToLibraryCollection(card.Title, card.ImageUrl), library,
            ControlsForLibrary(libraryType));
    }

    /// <summary>
    /// The collection page's Sort and Filter vocabulary for its library's type, as CatalogSort.forLibrary and
    /// TvLibraryBrowseFacets.availableFor read that type; null keeps the all-video set (a mixed library).
    /// </summary>
    internal static string? ControlsForLibrary(string? libraryType) => libraryType?.Trim().ToLowerInvariant() switch
    {
        "movie" or "movies" or "film" => "movie",
        "series" or "show" or "shows" or "tv" => "series",
        "audiobook" or "audiobooks" => "audiobook",
        _ => null,
    };

    /// <summary>PersonalListViewModels.kt: cross-library, forty cards, server's stored list order.</summary>
    public static LibraryCatalogSource Personal(string kind, LibraryBrowseFeed library) => kind switch
    {
        "watchlist" => new("Watchlist", new(null, null, new() { Sort = LibrarySortOption.ListOrder }, PersonalList: kind), library),
        "favorites" => new("Favorites", new(null, null, new() { Sort = LibrarySortOption.ListOrder }, PersonalList: kind), library),
        _ => throw new ArgumentException("Unknown personal list.", nameof(kind)),
    };

    /// <summary>
    /// TvPersonalScreens.kt TvFavoritesInline keeps its media kind local, while
    /// rememberPersonalListControls shares sort/facets with the standalone Favorites screen.
    /// </summary>
    public LibraryCatalogSource ForInlineFavorites()
    {
        if (Query.PersonalList != "favorites") throw new InvalidOperationException("Only Favorites has inline media kinds.");
        return new LibraryCatalogSource(Title, Query with { MediaType = "movie" }, library)
        {
            _personalControls = _personalControls ?? this,
        };
    }

    public void SetFavoriteMediaType(string mediaType)
    {
        if (_personalControls is null) throw new InvalidOperationException("Media kinds belong to inline Favorites only.");
        if (mediaType is not ("movie" or "series")) throw new ArgumentException("Unknown favorite media kind.", nameof(mediaType));
        _query = _query with { MediaType = mediaType };
        _resultQuery = null;
    }

    public void SetFilter(LibraryBrowseFilter filter)
    {
        if (_personalControls is { } controls) controls.SetFilter(filter);
        else _query = _query with { Filter = filter };
        _resultQuery = null;
    }

    /// <summary>The values the Filter panel offers for this source.</summary>
    public Task<LibraryFacetValues> FiltersAsync(GridFeed grids, CancellationToken cancellationToken = default) =>
        grids.FiltersAsync(IsCollection ? null : Query.LibraryId, Query.CollectionId, Query.UserCollection, Query.PersonalList, cancellationToken);

    public async Task<GridPageResult> LoadPageAsync(GridFeed grids, ArtworkWidths widths, GridRequest request,
        CancellationToken cancellationToken = default)
    {
        var requestedQuery = Query;
        var page = await grids.BrowseAsync(requestedQuery, widths, request.After, request.Shown, cancellationToken).ConfigureAwait(false);
        if (Query == requestedQuery)
        {
            _resultQuery = requestedQuery;
            if (!request.Append) _libraryHasItems = page.LibraryHasItems;
            _total = page.Total;
        }
        return page;
    }
}
