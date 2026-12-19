using Bale.Core.Browse;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class RustPortCatalogBrowseDifferentialTests
{
    // Library types, sides and wire values: casing, whitespace, .NET's casing edge cases (U+0130
    // stays, Kelvin sign lowers to k), lone surrogates and plain unknowns.
    private static readonly string?[] Words =
    [
        null, "", " ", "movie", " Movies ", "FILM", "series", "Show", "shows", "tv", "TV ", "episode", "audiobook",
        "Audiobooks", "manga", "ebook", "ebooks", "book", "Books", "comic", "COMICS", "reading", "music", "mixed",
        "movİe", "Kv", "series ", " tv", "\uD800movie", "movie\uDC00", "title", "sort_title",
        " Recently_Added ", "rating", "RATING_IMDB", "rating_rt_critic", "latest_episode_added", "plays", "date_viewed",
        "narrator", "author", "series", "runtime", "bitrate", "resolution", "progress", "content_rating", "year",
        "release_date", "last_air_date", "added_at", "rating_tmdb", "rating_rt_audience", "ıtle", "TİTLE",
    ];

    private static readonly string[] RatingSources = ["imdb", "tmdb", "rt_critic", "rt_audience", "RT_CRITIC", "other"];

    private static CatalogSortRelevance RandomRelevance(Random rng) => rng.Next(4) switch
    {
        0 => CatalogSortRelevance.Any,
        1 => CatalogSortRelevance.AllVideo,
        2 => CatalogSortRelevance.Only((CatalogSortScope)rng.Next(6)),
        // Out-of-range kinds and scopes behave as the C# switches do.
        _ => new CatalogSortRelevance((CatalogSortRelevanceKind)rng.Next(-1, 5), (CatalogSortScope)rng.Next(-1, 8)),
    };

    [Fact]
    public void FieldTableMatchesReference()
    {
        Assert.Equal(CatalogSortFieldReference.All.Count, CatalogSortField.All.Count);
        for (var i = 0; i < CatalogSortField.All.Count; i++)
        {
            var (rust, reference) = (CatalogSortField.All[i], CatalogSortFieldReference.All[i]);
            Assert.Equal(reference.Label, rust.Label);
            Assert.Equal(reference.Wire, rust.Wire);
            Assert.Equal(reference.DescendingByDefault, rust.DescendingByDefault);
            Assert.Equal(reference.Personalized, rust.Personalized);
            Assert.Equal(reference.DirectionStyle, rust.DirectionStyle);
            Assert.Equal(reference.RatingSource, rust.RatingSource);
            Assert.Equal(reference.DirectionLabel(true), rust.DirectionLabel(true));
            Assert.Equal(reference.DirectionLabel(false), rust.DirectionLabel(false));
        }

        Assert.Same(CatalogSortField.All[15], CatalogSortField.DateViewed);
        Assert.Same(CatalogSortField.All[19], CatalogSortField.Series);
    }

    [Fact]
    public void RelevanceAndWireLookupsMatchReference()
    {
        foreach (var type in Words)
        {
            Assert.Equal(CatalogSortFieldReference.FromWire(type)?.Wire, CatalogSortField.FromWire(type)?.Wire);
            foreach (var scope in Words)
            {
                Assert.Equal(CatalogSortRelevanceReference.ForLibrary(type, scope), CatalogSortRelevance.ForLibrary(type, scope));
            }
        }
    }

    [Fact]
    public void LabelsAppliesToAndOptionsMatchReference()
    {
        var rng = new Random(0x5EED_1901);
        for (var trial = 0; trial < 1500; trial++)
        {
            var relevance = RandomRelevance(rng);
            var personalized = rng.Next(2) == 0;
            var sources = RatingSources.Where(_ => rng.Next(2) == 0).ToArray();
            IReadOnlySet<string> shown = rng.Next(3) == 0
                ? new HashSet<string>(sources, StringComparer.OrdinalIgnoreCase)
                : new HashSet<string>(sources, StringComparer.Ordinal);
            var keepIndex = rng.Next(-1, CatalogSortField.All.Count);

            var expected = CatalogSortFieldReference.Options(relevance, personalized, shown,
                keepIndex < 0 ? null : CatalogSortFieldReference.All[keepIndex]);
            var actual = CatalogSortField.Options(relevance, personalized, shown,
                keepIndex < 0 ? null : CatalogSortField.All[keepIndex]);
            Assert.Equal(expected.Select(field => field.Wire), actual.Select(field => field.Wire));

            var index = rng.Next(CatalogSortField.All.Count);
            Assert.Equal(CatalogSortFieldReference.All[index].AppliesTo(relevance), CatalogSortField.All[index].AppliesTo(relevance));
            Assert.Equal(CatalogSortFieldReference.All[index].LabelFor(relevance), CatalogSortField.All[index].LabelFor(relevance));
        }
    }

    private static MediaCard Card(string id) =>
        new(id, "movie", id, null, null, null, null, null, null, null, null, null, null, [], null, null, null);

    // Ids include case variants and lone surrogates, which ordinal comparison keeps apart.
    private static readonly string[] Ids = ["a", "b", "c", "d", "A", "e", "\uD800", "\uD801", "f", "g", "h"];

    private static MediaCard[] RandomCards(Random rng) =>
        Enumerable.Range(0, rng.Next(0, 6)).Select(_ => Card(Ids[rng.Next(Ids.Length)])).ToArray();

    private static void AssertSame(CatalogGridResultsReference expected, CatalogGridResults actual)
    {
        Assert.Equal(expected.Items.Count, actual.Items.Count);
        for (var i = 0; i < expected.Items.Count; i++) Assert.Same(expected.Items[i], actual.Items[i]);
        Assert.Same(expected.Continuation, actual.Continuation);
        Assert.Same(expected.CollectionSections, actual.CollectionSections);
        Assert.Equal(expected.HasMore, actual.HasMore);
        Assert.Equal(expected.HasLoaded, actual.HasLoaded);
        Assert.Equal(expected.IsLoading, actual.IsLoading);
        Assert.Equal(expected.Unavailable, actual.Unavailable);
        Assert.Equal(expected.Error, actual.Error);
        Assert.Equal(expected.LoadMoreError, actual.LoadMoreError);
    }

    [Fact]
    public void GridResultsMatchReferenceOverRandomSequences()
    {
        var rng = new Random(0x5EED_1902);
        IReadOnlyList<LibraryCollectionSection> shelves = [new LibraryCollectionSection("Shelf", [])];
        for (var trial = 0; trial < 300; trial++)
        {
            var expected = new CatalogGridResultsReference();
            var actual = new CatalogGridResults();
            var requests = new List<(CatalogGridRequest Expected, CatalogGridRequest Actual)>();
            for (var step = 0; step < 40; step++)
            {
                switch (rng.Next(9))
                {
                    case 0:
                        requests.Add((expected.Begin(), actual.Begin()));
                        break;
                    case 1:
                    {
                        var retry = rng.Next(2) == 0;
                        var (e, a) = (expected.BeginMore(retry), actual.BeginMore(retry));
                        Assert.Equal(e is null, a is null);
                        if (e is not null && a is not null)
                        {
                            Assert.Equal(e.Generation, a.Generation);
                            Assert.Same(e.Continuation, a.Continuation);
                            requests.Add((e, a));
                        }
                        break;
                    }
                    case 2:
                    case 3:
                    case 4:
                    {
                        if (requests.Count == 0) break;
                        var (e, a) = requests[rng.Next(requests.Count)];
                        var cards = RandomCards(rng);
                        var continuation = rng.Next(3) == 0 ? null : new SearchContinuation("next", ["next"]);
                        var page = new SearchResultPage(cards, 100, true, continuation)
                        {
                            CollectionSections = rng.Next(5) == 0 ? shelves : null,
                        };
                        Assert.Equal(expected.Apply(e, page), actual.Apply(a, page));
                        break;
                    }
                    case 5:
                    {
                        if (requests.Count == 0) break;
                        var (e, a) = requests[rng.Next(requests.Count)];
                        var notFound = rng.Next(4) == 0;
                        var message = rng.Next(2) == 0 ? null : "Server said no";
                        Assert.Equal(expected.Fail(e, notFound, message), actual.Fail(a, notFound, message));
                        break;
                    }
                    case 6:
                    {
                        var card = Card(Ids[rng.Next(Ids.Length)]);
                        expected.UpdateCard(card);
                        actual.UpdateCard(card);
                        break;
                    }
                    case 7:
                    {
                        var card = Card(Ids[rng.Next(Ids.Length)]);
                        var index = rng.Next(-1, 8);
                        expected.Replace(index, card);
                        actual.Replace(index, card);
                        break;
                    }
                    default:
                        expected.StopLoading();
                        actual.StopLoading();
                        break;
                }

                AssertSame(expected, actual);
            }
        }
    }

    private static void AssertSame(LibraryBrowseStateReference expected, LibraryBrowseState actual)
    {
        Assert.Equal(expected.Generation, actual.Generation);
        Assert.Same(expected.Query, actual.Query);
        Assert.Equal(expected.Items.Count, actual.Items.Count);
        for (var i = 0; i < expected.Items.Count; i++) Assert.Same(expected.Items[i], actual.Items[i]);
        Assert.Same(expected.Continuation, actual.Continuation);
        Assert.Equal(expected.HasMore, actual.HasMore);
        Assert.Equal(expected.IsLoading, actual.IsLoading);
        Assert.Equal(expected.IsLoadingMore, actual.IsLoadingMore);
        Assert.Equal(expected.Error, actual.Error);
        Assert.Equal(expected.LibraryHasItems, actual.LibraryHasItems);
    }

    [Fact]
    public void LibraryBrowseStateMatchesReferenceOverRandomSequences()
    {
        var rng = new Random(0x5EED_1903);
        for (var trial = 0; trial < 300; trial++)
        {
            var expected = new LibraryBrowseStateReference();
            var actual = new LibraryBrowseState();
            var requests = new List<(LibraryBrowseRequest Expected, LibraryBrowseRequest Actual)>();
            for (var step = 0; step < 40; step++)
            {
                switch (rng.Next(6))
                {
                    case 0:
                    {
                        var query = new LibraryBrowseQuery("7", "movie", new LibraryBrowseFilter());
                        requests.Add((expected.Begin(query), actual.Begin(query)));
                        break;
                    }
                    case 1:
                    {
                        var (e, a) = (expected.BeginMore(), actual.BeginMore());
                        Assert.Equal(e is null, a is null);
                        if (e is not null && a is not null)
                        {
                            Assert.Equal(e.Generation, a.Generation);
                            Assert.Same(e.Query, a.Query);
                            Assert.Same(e.Continuation, a.Continuation);
                            requests.Add((e, a));
                        }
                        break;
                    }
                    case 2:
                    case 3:
                    {
                        if (requests.Count == 0) break;
                        var (e, a) = requests[rng.Next(requests.Count)];
                        var continuation = rng.Next(3) == 0 ? null : new LibraryBrowseContinuation("next", "key", ["next"]);
                        bool? hasItems = rng.Next(3) switch { 0 => null, 1 => false, _ => true };
                        var result = new LibraryBrowseResult(RandomCards(rng), continuation, hasItems);
                        Assert.Equal(expected.Apply(e, result), actual.Apply(a, result));
                        break;
                    }
                    case 4:
                    {
                        if (requests.Count == 0) break;
                        var (e, a) = requests[rng.Next(requests.Count)];
                        var error = new InvalidOperationException($"Offline {step}");
                        Assert.Equal(expected.Fail(e, error), actual.Fail(a, error));
                        break;
                    }
                    default:
                    {
                        var card = Card(Ids[rng.Next(Ids.Length)]);
                        expected.UpdateCard(card);
                        actual.UpdateCard(card);
                        break;
                    }
                }

                AssertSame(expected, actual);
            }
        }
    }

    private static (Type? Error, T Value) Run<T>(Func<T> function)
    {
        try { return (null, function()); }
        catch (Exception error) { return (error.GetType(), default!); }
    }

    [Fact]
    public void LayoutNavigationAndScopeMatchReference()
    {
        var rng = new Random(0x5EED_1904);
        int[] edgeInts = [int.MinValue, -7, -1, 0, 1, 2, 5, 8, 17, 24, int.MaxValue];
        double[] edgeDoubles = [double.NaN, double.NegativeInfinity, -250, -0.5, 0, 0.5, 1, 94, 188, 249.5, 1000, double.PositiveInfinity];
        int Int() => rng.Next(4) == 0 ? edgeInts[rng.Next(edgeInts.Length)] : rng.Next(-3, 40);
        double Double() => rng.Next(3) == 0 ? edgeDoubles[rng.Next(edgeDoubles.Length)] : Math.Round(rng.NextDouble() * 2000 - 200, 2);

        for (var trial = 0; trial < 5000; trial++)
        {
            var (index, count, columns) = (Int(), Int(), Int());
            var (pitch, lead, current) = (Double(), Double(), Double());
            double? destination = rng.Next(2) == 0 ? null : Double();
            var expected = Run(() => CatalogGridLayoutReference.RestingOffset(index, count, columns, pitch, lead, current, destination));
            var actual = Run(() => CatalogGridLayout.RestingOffset(index, count, columns, pitch, lead, current, destination));
            Assert.Equal(expected.Error, actual.Error);
            Assert.Equal(expected.Value, actual.Value);

            var (available, margin) = (Double(), Double());
            var measured = Run(() => CatalogGridLayoutReference.Measure(available, columns, margin));
            var layout = Run(() => CatalogGridLayout.Measure(available, columns, margin));
            Assert.Equal(measured.Error, layout.Error);
            Assert.Equal(measured.Value.ItemWidth, layout.Value.ItemWidth);
            Assert.Equal(measured.Value.CardWidth, layout.Value.CardWidth);

            var direction = (GridDirection)rng.Next(-1, 5);
            Assert.Equal(CatalogGridNavigationReference.Move(index, count, columns, direction),
                CatalogGridNavigation.Move(index, count, columns, direction));
        }

        string?[] scopes = [null, "", "movie", "series", "Movie", " series", "music"];
        foreach (var scope in scopes)
        {
            foreach (var type in Words)
            {
                Assert.Equal(SectionBrowseSourceReference.MatchesMediaScope(scope, type),
                    new SectionBrowseSource("row", "Row", MediaScope: scope).MatchesMediaScope(type));
            }
        }
    }
}
