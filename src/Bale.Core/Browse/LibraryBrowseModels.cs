using System.Globalization;

namespace Bale.Core.Browse;

/// <summary>
/// TvLibraryDetailViewModel.kt TvLibrarySortOption: one Sort panel entry, a catalog field from the
/// shared <see cref="CatalogSortField"/> list (the web client's names, order and directions), or a
/// "keep the source's own order" entry that sends no sort.
/// </summary>
public sealed record LibrarySortOption(string Label, string Field, bool DescendingByDefault = true)
{
    public static LibrarySortOption CollectionOrder { get; } = new("Collection Order", string.Empty, false);
    public static LibrarySortOption ListOrder { get; } = new("Recently Saved", string.Empty, false);
    public static LibrarySortOption Title { get; } = Of(CatalogSortField.Title);
    public static LibrarySortOption DateAdded { get; } = Of(CatalogSortField.DateAdded);

    /// <summary>Null for the source-order entries.</summary>
    public CatalogSortField? SortField => CatalogSortField.All.FirstOrDefault(sortField => sortField.Wire == Field);

    public static LibrarySortOption Of(CatalogSortField field, CatalogSortRelevance relevance = default) =>
        new(field.LabelFor(relevance), field.Wire, field.DescendingByDefault);

    /// <summary>TvLibrarySortOption.fromWire: the entry for a stored field, or null when this client doesn't know it.</summary>
    public static LibrarySortOption? FromWire(string? field, string? mediaType) =>
        CatalogSortField.FromWire(field) is { } known ? Of(known, CatalogSortRelevance.ForLibrary(mediaType)) : null;

    /// <summary>
    /// availableFor / availableForCollection: a library grid lists its scope's fields with the
    /// per-viewer ones; a library collection leads with Collection Order and leaves the per-viewer
    /// ones out (it resolves without a viewer). The active sort always stays listed.
    /// </summary>
    public static IReadOnlyList<LibrarySortOption> For(string? mediaType, bool collection = false,
        IReadOnlySet<string>? shownRatingSources = null, LibrarySortOption? current = null)
    {
        var relevance = CatalogSortRelevance.ForLibrary(mediaType);
        var fields = CatalogSortField.Options(relevance, !collection, shownRatingSources ?? NoRatingSources, current?.SortField)
            .Select(field => Of(field, relevance));
        return collection ? [CollectionOrder, .. fields] : fields.ToList();
    }

    /// <summary>availableForPersonalList: Recently Saved, then every field except the per-viewer ones.</summary>
    public static IReadOnlyList<LibrarySortOption> ForPersonal(IReadOnlySet<string>? shownRatingSources = null, LibrarySortOption? current = null) =>
        [ListOrder, .. CatalogSortField.Options(CatalogSortRelevance.Any, false, shownRatingSources ?? NoRatingSources, current?.SortField).Select(field => Of(field))];

    public string DirectionLabel(bool descending) => SortField?.DirectionLabel(descending) ?? "Default";

    private static readonly IReadOnlySet<string> NoRatingSources = new HashSet<string>();
}

public enum LibraryFacet
{
    Genre, Decade, WatchStatus, ContentRating, Resolution, DynamicRange, Studio, Network, Country,
    AudioLanguage, SubtitleLanguage, OriginalLanguage, Author, Narrator, Series,
}

public sealed record LibraryFacetOption(string Value, string Label);

/// <summary>TvLibraryBrowseFacets.kt: vocabulary and dimension order, not arbitrary server fields.</summary>
public static class LibraryFacets
{
    public static IReadOnlyList<LibraryFacet> For(string? mediaType) => mediaType == "audiobook"
        ? [LibraryFacet.Genre, LibraryFacet.Author, LibraryFacet.Narrator, LibraryFacet.Series, LibraryFacet.Decade, LibraryFacet.WatchStatus]
        : [LibraryFacet.Genre, LibraryFacet.Decade, LibraryFacet.WatchStatus, LibraryFacet.ContentRating, LibraryFacet.Resolution,
            LibraryFacet.DynamicRange, LibraryFacet.Studio, LibraryFacet.Network, LibraryFacet.Country,
            LibraryFacet.AudioLanguage, LibraryFacet.SubtitleLanguage, LibraryFacet.OriginalLanguage];

    public static string Title(this LibraryFacet facet) => facet switch
    {
        LibraryFacet.WatchStatus => "Watch Status",
        LibraryFacet.ContentRating => "Content Rating",
        LibraryFacet.DynamicRange => "Dynamic Range",
        LibraryFacet.AudioLanguage => "Audio Language",
        LibraryFacet.SubtitleLanguage => "Subtitle Language",
        LibraryFacet.OriginalLanguage => "Original Language",
        _ => facet.ToString(),
    };

    /// <param name="options">What the server offers; without it only the fixed facets have values.</param>
    public static IReadOnlyList<LibraryFacetOption> Options(this LibraryFacet facet, LibraryFacetValues? options) => facet switch
    {
        LibraryFacet.Decade => new[] { 2020, 2010, 2000, 1990, 1980, 1970, 1960 }
            .Select(year => new LibraryFacetOption(year.ToString(CultureInfo.InvariantCulture), $"{year}s")).ToList(),
        LibraryFacet.DynamicRange => [new("hdr", "HDR"), new("dolby_vision", "Dolby Vision")],
        LibraryFacet.WatchStatus => [new("unwatched", "Unwatched"), new("in_progress", "In Progress"), new("watched", "Watched"), new("favorited", "Favorited"), new("watchlist", "Watchlist")],
        _ => (facet switch
        {
            LibraryFacet.Genre => options?.Genres,
            LibraryFacet.ContentRating => options?.ContentRatings,
            LibraryFacet.Resolution => options?.Resolutions,
            LibraryFacet.Studio => options?.Studios,
            LibraryFacet.Network => options?.Networks,
            LibraryFacet.Country => options?.Countries,
            LibraryFacet.AudioLanguage => options?.AudioLanguages,
            LibraryFacet.SubtitleLanguage => options?.SubtitleLanguages,
            LibraryFacet.OriginalLanguage => options?.OriginalLanguages,
            LibraryFacet.Author => options?.Authors,
            LibraryFacet.Narrator => options?.Narrators,
            LibraryFacet.Series => options?.Series,
            _ => null,
        } ?? []).Select(value => new LibraryFacetOption(value, value)).ToList(),
    };
}

/// <summary>Immutable applied/draft selections. Watch status is single-select; every other facet is OR within its dimension.</summary>
public sealed record LibraryFacetSelection
{
    public bool MatchAll { get; init; } = true;
    public IReadOnlyDictionary<LibraryFacet, IReadOnlyList<string>> Values { get; init; } = new Dictionary<LibraryFacet, IReadOnlyList<string>>();
    public IReadOnlyList<string> Selected(LibraryFacet facet) => Values.TryGetValue(facet, out var values) ? values : [];
    public int ActiveCount => Values.Count(pair => pair.Value.Count > 0);
    public bool CanReset => ActiveCount > 0 || !MatchAll;

    public LibraryFacetSelection Toggle(LibraryFacet facet, string value)
    {
        var values = Selected(facet).ToList();
        if (!values.Remove(value))
        {
            if (facet == LibraryFacet.WatchStatus) values.Clear();
            values.Add(value);
        }

        var next = new Dictionary<LibraryFacet, IReadOnlyList<string>>(Values);
        if (values.Count == 0) next.Remove(facet);
        else next[facet] = values;
        return this with { Values = next };
    }

    public LibraryFacetSelection Clear(LibraryFacet facet) => this with
    {
        Values = Values.Where(pair => pair.Key != facet).ToDictionary(pair => pair.Key, pair => pair.Value),
    };
}

public sealed record LibraryBrowseFilter
{
    public LibrarySortOption Sort { get; init; } = LibrarySortOption.DateAdded;
    public bool Descending { get; init; } = true;
    public string? NamePrefix { get; init; }
    public LibraryFacetSelection Facets { get; init; } = new();
    public bool ShowsAlphabet => Sort.Field == "title";

    // Re-selecting the active sort flips direction, without losing an A–Z prefix.
    public LibraryBrowseFilter SelectSort(LibrarySortOption sort) => Sort == sort && sort.Field.Length == 0 ? this : this with
    {
        Sort = sort,
        Descending = sort.Field.Length > 0 && (Sort == sort ? !Descending : sort.DescendingByDefault),
    };

    /// <param name="prefix">A letter, or # for the titles that start with anything else (the server's own word for them).</param>
    public LibraryBrowseFilter SelectPrefix(string? prefix) => this with
    {
        NamePrefix = prefix is null or "All" or "" ? null : prefix.ToUpperInvariant(),
    };

    // Applying the facet panel clears the per-visit prefix, as on Android TV.
    public LibraryBrowseFilter ApplyFacets(LibraryFacetSelection facets) => this with { Facets = facets, NamePrefix = null };
}

public sealed record LibraryBrowseQuery(string? LibraryId, string? MediaType, LibraryBrowseFilter Filter, string? CollectionId = null,
    bool UserCollection = false, string? PersonalList = null);

/// <summary>Grid moves are column-preserving and never wrap a row, including a short final row.</summary>
public static class LibraryGridNavigation
{
    public const int Columns = 6;
    public const int LoadMoreRows = 8;
    public static bool IsNearEnd(int lastVisible, int count) => count > 0 && lastVisible >= Math.Max(0, count - Columns * LoadMoreRows);

    public static int Move(int index, int count, int horizontal, int vertical)
    {
        if (index < 0 || index >= count) return index;
        var target = index + horizontal + vertical * Columns;
        if (target < 0 || target >= count || (horizontal != 0 && target / Columns != index / Columns)) return index;
        return target;
    }
}
