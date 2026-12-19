// The C# originals of slice 19 (docs/rust-port.md), kept to compare with the Rust port.
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

internal static class CatalogSortRelevanceReference
{
    public static CatalogSortRelevance ForLibrary(string? libraryType, string? mediaScope = null) =>
        (libraryType?.Trim().ToLowerInvariant() ?? string.Empty) switch
        {
            "movie" or "movies" or "film" => CatalogSortRelevance.Only(CatalogSortScope.Movie),
            "series" or "show" or "shows" or "tv" => CatalogSortRelevance.Only(CatalogSortScope.Series),
            "audiobook" or "audiobooks" => CatalogSortRelevance.Only(CatalogSortScope.Audiobook),
            "manga" => CatalogSortRelevance.Only(CatalogSortScope.Manga),
            "ebook" or "ebooks" or "book" or "books" or "comic" or "comics" or "reading" => CatalogSortRelevance.Only(CatalogSortScope.Ebook),
            _ => mediaScope?.Trim().ToLowerInvariant() switch
            {
                "movie" => CatalogSortRelevance.Only(CatalogSortScope.Movie),
                "series" => CatalogSortRelevance.Only(CatalogSortScope.Series),
                _ => CatalogSortRelevance.AllVideo,
            },
        };
}

internal sealed class CatalogSortFieldReference
{
    private static readonly CatalogSortScope[] Video = [CatalogSortScope.Movie, CatalogSortScope.Series, CatalogSortScope.Episode];
    private static readonly CatalogSortScope[] Media = [.. Video, CatalogSortScope.Audiobook, CatalogSortScope.Ebook];
    private static readonly CatalogSortScope[] MediaAndManga = [.. Media, CatalogSortScope.Manga];

    private static bool IsReading(CatalogSortRelevance relevance) =>
        relevance.Kind == CatalogSortRelevanceKind.Only && relevance.Scope is CatalogSortScope.Ebook or CatalogSortScope.Manga;

    private readonly HashSet<CatalogSortScope> _scopes;

    private CatalogSortFieldReference(string label, string wire, bool descendingByDefault, bool personalized, CatalogSortScope[] scopes,
        CatalogSortDirectionStyle style, string? ratingSource = null)
    {
        Label = label;
        Wire = wire;
        DescendingByDefault = descendingByDefault;
        Personalized = personalized;
        _scopes = [.. scopes];
        DirectionStyle = style;
        RatingSource = ratingSource;
    }

    public string Label { get; }
    public string Wire { get; }
    public bool DescendingByDefault { get; }
    /// <summary>Ordered by this profile's own watching, so only offered where the server sorts per viewer.</summary>
    public bool Personalized { get; }
    public CatalogSortDirectionStyle DirectionStyle { get; }
    /// <summary>Offered only while the server shows this rating source.</summary>
    public string? RatingSource { get; }

    public static CatalogSortFieldReference Title { get; } = new("Title", "title", false, false, MediaAndManga, CatalogSortDirectionStyle.Alphabetical);
    public static CatalogSortFieldReference DateAdded { get; } = new("Date Added", "added_at", true, false, MediaAndManga, CatalogSortDirectionStyle.Chronological);
    public static CatalogSortFieldReference ReleaseDate { get; } = new("Release Date", "release_date", true, false, MediaAndManga, CatalogSortDirectionStyle.Chronological);
    public static CatalogSortFieldReference LatestEpisodeAirDate { get; } = new("Latest Episode Air Date", "last_air_date", true, false,
        [CatalogSortScope.Series, CatalogSortScope.Episode], CatalogSortDirectionStyle.Chronological);
    public static CatalogSortFieldReference LatestEpisodeAdded { get; } = new("Latest Episode Added", "latest_episode_added", true, false,
        [CatalogSortScope.Series], CatalogSortDirectionStyle.Chronological);
    public static CatalogSortFieldReference Year { get; } = new("Year", "year", true, false, MediaAndManga, CatalogSortDirectionStyle.Chronological);
    public static CatalogSortFieldReference ContentRating { get; } = new("Content Rating", "content_rating", false, false, Video, CatalogSortDirectionStyle.Alphabetical);
    public static CatalogSortFieldReference Duration { get; } = new("Duration", "runtime", true, false, Media, CatalogSortDirectionStyle.Length);
    public static CatalogSortFieldReference ImdbRating { get; } = new("IMDb Rating", "rating_imdb", true, false, Video, CatalogSortDirectionStyle.Magnitude);
    public static CatalogSortFieldReference TmdbRating { get; } = new("TMDB Rating", "rating_tmdb", true, false, Video, CatalogSortDirectionStyle.Magnitude);
    public static CatalogSortFieldReference RtCriticRating { get; } = new("RT Critic Rating", "rating_rt_critic", true, false, Video,
        CatalogSortDirectionStyle.Magnitude, "rt_critic");
    public static CatalogSortFieldReference RtAudienceRating { get; } = new("RT Audience Rating", "rating_rt_audience", true, false, Video,
        CatalogSortDirectionStyle.Magnitude, "rt_audience");
    public static CatalogSortFieldReference Resolution { get; } = new("Resolution", "resolution", true, false, Video, CatalogSortDirectionStyle.Magnitude);
    public static CatalogSortFieldReference Bitrate { get; } = new("Bitrate", "bitrate", true, false, Media, CatalogSortDirectionStyle.Magnitude);
    public static CatalogSortFieldReference Progress { get; } = new("Progress", "progress", true, true, MediaAndManga, CatalogSortDirectionStyle.Magnitude);
    public static CatalogSortFieldReference DateViewed { get; } = new("Date Viewed", "date_viewed", true, true, MediaAndManga, CatalogSortDirectionStyle.Chronological);
    public static CatalogSortFieldReference Plays { get; } = new("Plays", "plays", true, true, MediaAndManga, CatalogSortDirectionStyle.Count);
    public static CatalogSortFieldReference Author { get; } = new("Author", "author", false, false,
        [CatalogSortScope.Audiobook, CatalogSortScope.Ebook, CatalogSortScope.Manga], CatalogSortDirectionStyle.Alphabetical);
    public static CatalogSortFieldReference Narrator { get; } = new("Narrator", "narrator", false, false, [CatalogSortScope.Audiobook], CatalogSortDirectionStyle.Alphabetical);
    public static CatalogSortFieldReference Series { get; } = new("Series", "series", false, false,
        [CatalogSortScope.Audiobook, CatalogSortScope.Ebook], CatalogSortDirectionStyle.Alphabetical);

    /// <summary>Every field, in display order.</summary>
    public static IReadOnlyList<CatalogSortFieldReference> All { get; } =
    [
        Title, DateAdded, ReleaseDate, LatestEpisodeAirDate, LatestEpisodeAdded, Year, ContentRating, Duration,
        ImdbRating, TmdbRating, RtCriticRating, RtAudienceRating, Resolution, Bitrate, Progress, DateViewed, Plays,
        Author, Narrator, Series,
    ];

    /// <summary>CatalogSortText.kt labelRes: ebook and manga lists say "Date Read" and "Reads".</summary>
    public string LabelFor(CatalogSortRelevance relevance) => IsReading(relevance) && ReferenceEquals(this, DateViewed) ? "Date Read"
        : IsReading(relevance) && ReferenceEquals(this, Plays) ? "Reads"
        : Label;

    /// <summary>CatalogSortText.kt directionLabelRes.</summary>
    public string DirectionLabel(bool descending) => DirectionStyle switch
    {
        CatalogSortDirectionStyle.Alphabetical => descending ? "Z–A" : "A–Z",
        CatalogSortDirectionStyle.Chronological => descending ? "Newest" : "Oldest",
        CatalogSortDirectionStyle.Length => descending ? "Longest" : "Shortest",
        CatalogSortDirectionStyle.Count => descending ? "Most" : "Fewest",
        _ => descending ? "Highest" : "Lowest",
    };

    public bool AppliesTo(CatalogSortRelevance relevance) => relevance.Kind switch
    {
        CatalogSortRelevanceKind.Any => true,
        CatalogSortRelevanceKind.AllVideo => _scopes.IsSupersetOf(Video),
        _ => _scopes.Contains(relevance.Scope),
    };

    /// <summary>The field for a server sort value. Legacy aliases map as the web client maps them.</summary>
    public static CatalogSortFieldReference? FromWire(string? value)
    {
        var normalized = value?.Trim().ToLowerInvariant() ?? string.Empty;
        var canonical = normalized switch
        {
            "sort_title" => "title",
            "recently_added" => "added_at",
            "rating" => "rating_imdb",
            _ => normalized,
        };
        return All.FirstOrDefault(field => field.Wire == canonical);
    }

    /// <summary>
    /// CatalogSortFieldReference.options: the fields one list offers, in display order. A rating sort whose
    /// source the server doesn't show is left out. <paramref name="keep"/>, the field the list is
    /// sorted by now, is always listed, so a restored sort the list wouldn't offer stays visible.
    /// </summary>
    public static IReadOnlyList<CatalogSortFieldReference> Options(CatalogSortRelevance relevance, bool includePersonalized,
        IReadOnlySet<string> shownRatingSources, CatalogSortFieldReference? keep = null) =>
        All.Where(field => ReferenceEquals(field, keep) || ((includePersonalized || !field.Personalized) && field.AppliesTo(relevance)
            && (field.RatingSource is null || shownRatingSources.Contains(field.RatingSource)))).ToList();
}

internal sealed class CatalogGridResultsReference
{
    private readonly List<MediaCard> _items = [];
    private readonly HashSet<string> _ids = new(StringComparer.Ordinal);
    private int _generation;

    public IReadOnlyList<MediaCard> Items => _items;

    public void Replace(int index, MediaCard card)
    {
        if (index >= 0 && index < _items.Count) _items[index] = card;
    }
    public IReadOnlyList<LibraryCollectionSection>? CollectionSections { get; private set; }
    public SearchContinuation? Continuation { get; private set; }
    public bool HasMore => Continuation is not null && !Unavailable;
    public bool HasLoaded { get; private set; }
    public bool IsLoading { get; private set; }
    public bool Unavailable { get; private set; }
    public string? Error { get; private set; }
    public string? LoadMoreError { get; private set; }

    public CatalogGridRequest Begin()
    {
        _generation++;
        _items.Clear();
        _ids.Clear();
        CollectionSections = null;
        Continuation = null;
        HasLoaded = Unavailable = false;
        Error = LoadMoreError = null;
        IsLoading = true;
        return new CatalogGridRequest(_generation, null, false);
    }

    public CatalogGridRequest? BeginMore(bool retry = false)
    {
        if (IsLoading || !HasMore || (LoadMoreError is not null && !retry)) return null;
        IsLoading = true;
        LoadMoreError = null;
        return new CatalogGridRequest(_generation, Continuation, true);
    }

    public bool Apply(CatalogGridRequest request, SearchResultPage page)
    {
        if (request.Generation != _generation) return false;
        var before = _items.Count;
        CollectionSections = page.CollectionSections;
        // The complete Collections listing preserves the server's card slots and shelf membership.
        _items.AddRange(CollectionSections is null ? page.Cards.Where(card => _ids.Add(card.ContentId)) : page.Cards);
        Continuation = page.Continuation;
        IsLoading = false;
        HasLoaded = true;
        Error = null;
        // TvCatalogGrid.kt pauses automatic paging if a successful page adds nothing; Retry re-arms it.
        LoadMoreError = request.Append && page.HasMore && before == _items.Count ? "Couldn't load more" : null;
        return true;
    }

    public bool Fail(CatalogGridRequest request, bool notFound = false, string? errorMessage = null)
    {
        if (request.Generation != _generation) return false;
        IsLoading = false;
        Unavailable = notFound;
        if (notFound) Continuation = null;
        else if (request.Append) LoadMoreError = "Couldn't load more";
        else Error = errorMessage ?? "Couldn't load this row.";
        return true;
    }

    public void UpdateCard(MediaCard card)
    {
        var index = _items.FindIndex(item => item.ContentId == card.ContentId);
        if (index >= 0) _items[index] = card;
    }

    /// <summary>Navigation cancels transport and fences late responses, but retains pages for Back.</summary>
    public void StopLoading()
    {
        _generation++;
        IsLoading = false;
    }
}


internal static class CatalogGridLayoutReference
{
    public static double RestingOffset(int index, int count, int columns, double pitch, double lead, double current,
        double? destination = null)
    {
        var row = index / columns;
        var lastRow = (count - 1) / columns;
        var first = Math.Max(0, row - 1);
        var last = Math.Min(row, Math.Max(0, lastRow - 1));
        // An in-flight row move already owns its resting line. Sampling the animation can put a new
        // focus move on a different line depending on which frame was on screen when it arrived.
        var currentRow = Math.Round(((destination ?? current) - lead) / pitch, MidpointRounding.AwayFromZero);
        return lead + Math.Clamp(currentRow, first, last) * pitch;
    }

    public static (double ItemWidth, double CardWidth) Measure(double availableWidth, int columns, double itemMargin)
    {
        if (columns <= 0) throw new ArgumentOutOfRangeException(nameof(columns));
        // Auto-sized fractional slots can round up during XAML layout and wrap the sixth card.
        // Round the whole slot down, not just the art, so all columns fit the measured viewport.
        var itemWidth = Math.Max(itemMargin + 1, Math.Floor(availableWidth / columns));
        return (itemWidth, itemWidth - itemMargin);
    }
}


internal static class CatalogGridNavigationReference
{
    public static int Move(int index, int count, int columns, GridDirection direction)
    {
        if (columns <= 0 || index < 0 || index >= count) return index;
        var target = direction switch
        {
            GridDirection.Left when index % columns > 0 => index - 1,
            GridDirection.Right when index % columns < columns - 1 => index + 1,
            GridDirection.Up => index - columns,
            GridDirection.Down => index + columns,
            _ => index,
        };
        return target >= 0 && target < count ? target : index;
    }
}


internal static class SectionBrowseSourceReference
{
    public static bool MatchesMediaScope(string? MediaScope, string? type) => MediaScope switch
    {
        "movie" => type?.Trim().ToLowerInvariant() is "movie" or "movies" or "film",
        "series" => type?.Trim().ToLowerInvariant() is "series" or "show" or "shows" or "tv" or "episode",
        _ => true,
    };
}


/// <summary>Only the newest filter generation may publish. Appending preserves existing card identities.</summary>
internal sealed class LibraryBrowseStateReference
{
    private readonly List<MediaCard> _items = [];
    private readonly HashSet<string> _ids = new(StringComparer.Ordinal);
    public int Generation { get; private set; }
    public LibraryBrowseQuery? Query { get; private set; }
    public IReadOnlyList<MediaCard> Items => _items;
    public LibraryBrowseContinuation? Continuation { get; private set; }
    public bool HasMore => Continuation is not null;
    public bool IsLoading { get; private set; }
    public bool IsLoadingMore { get; private set; }
    public string? Error { get; private set; }
    public bool? LibraryHasItems { get; private set; }

    public LibraryBrowseRequest Begin(LibraryBrowseQuery query)
    {
        Generation++;
        Query = query;
        _items.Clear();
        _ids.Clear();
        Continuation = null;
        Error = null;
        LibraryHasItems = null;
        IsLoading = true;
        IsLoadingMore = false;
        return new LibraryBrowseRequest(Generation, query, null, false);
    }

    public LibraryBrowseRequest? BeginMore()
    {
        if (Query is null || Continuation is null || IsLoading || IsLoadingMore || Error is not null) return null;
        IsLoadingMore = true;
        return new LibraryBrowseRequest(Generation, Query, Continuation, true);
    }

    public bool Apply(LibraryBrowseRequest request, LibraryBrowseResult result)
    {
        if (request.Generation != Generation) return false;
        foreach (var card in result.Cards)
        {
            if (_ids.Add(card.ContentId)) _items.Add(card);
        }

        Continuation = result.Continuation;
        if (!request.Append) LibraryHasItems = result.LibraryHasItems;
        IsLoading = IsLoadingMore = false;
        Error = null;
        return true;
    }

    public bool Fail(LibraryBrowseRequest request, Exception error)
    {
        if (request.Generation != Generation) return false;
        IsLoading = IsLoadingMore = false;
        Error = error.Message;
        return true;
    }

    public void UpdateCard(MediaCard card)
    {
        var index = _items.FindIndex(item => item.ContentId == card.ContentId);
        if (index >= 0) _items[index] = card;
    }
}
