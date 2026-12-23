using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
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

    private static readonly string[] Ids = ["a", "b", "c", "d", "A", "e", "é", "É", "f", "g", "h"];

    /// <summary>One answer as either list takes it.</summary>
    private sealed record Answer(SearchResultPage Reference, GridPageResult Page);

    private static void AssertSame(CatalogGridResultsReference expected, CatalogGridResults actual)
    {
        Assert.Equal(expected.Items.Select(card => card.ContentId), actual.Cards?.Names(0) ?? []);
        Assert.Equal(expected.Items.Count, actual.Count);
        Assert.Equal(expected.HasMore, actual.HasMore);
        Assert.Equal(expected.HasLoaded, actual.HasLoaded);
        Assert.Equal(expected.IsLoading, actual.IsLoading);
        Assert.Equal(expected.Unavailable, actual.Unavailable);
        Assert.Equal(expected.Error, actual.Error);
        Assert.Equal(expected.LoadMoreError, actual.LoadMoreError);
    }

    /// <summary>The list the grid pages use against the C# one it replaced, after every step.</summary>
    [Fact]
    public async Task GridResultsMatchReferenceOverRandomSequences()
    {
        var rng = new Random(0x5EED_1902);
        using var made = new TestGridPages();
        var pages = new List<Answer>();
        var shelves = new List<Answer>();
        for (var i = 0; i < 60; i++)
        {
            var ids = Enumerable.Range(0, rng.Next(0, 6)).Select(_ => Ids[rng.Next(Ids.Length)]).ToArray();
            // An empty page ends its query.
            var next = ids.Length == 0 || rng.Next(3) == 0 ? null : i.ToString();
            var cards = ids.Select(Card).ToArray();
            pages.Add(new(new SearchResultPage(cards, 100, true, next is null ? null : new SearchContinuation(next, [next])),
                await made.PageAsync(ids, next)));
            // A Collections list is whole, and shows a collection once on every shelf.
            if (i % 10 == 0)
                shelves.Add(new(new SearchResultPage(cards, 100, true, null) { CollectionSections = [new LibraryCollectionSection("Shelf", [])] },
                    await made.CollectionsAsync(("Shelf", ids))));
        }

        for (var trial = 0; trial < 250; trial++)
        {
            var expected = new CatalogGridResultsReference();
            using var actual = new CatalogGridResults();
            var requests = new List<(CatalogGridRequestReference Expected, GridRequest Actual)>();
            // Each edited card as it was before its last edit.
            var before = new Dictionary<string, MediaCard>();
            for (var step = 0; step < 40; step++)
            {
                switch (rng.Next(9))
                {
                    case 0:
                        requests.Add((expected.Begin(), actual.Begin()));
                        before.Clear();
                        break;
                    case 1 or 2:
                    {
                        var retry = rng.Next(2) == 0;
                        var (e, a) = (expected.BeginMore(retry), actual.BeginMore(retry));
                        Assert.Equal(e is null, a is null);
                        if (e is null || a is null) break;
                        Assert.Equal((e.Generation, e.Append), (a.Generation, a.Append));
                        Assert.True(JsonElement.DeepEquals(pages[int.Parse(e.Continuation!.Cursor)].Page.Next!.Next, a.After!.Next));
                        requests.Add((e, a));
                        break;
                    }
                    case 3 or 4 or 5 when requests.Count > 0:
                    {
                        // Each request is answered once, maybe long after its query.
                        var (e, a) = Take(requests);
                        var answer = !e.Append && rng.Next(5) == 0 ? shelves[rng.Next(shelves.Count)] : pages[rng.Next(pages.Count)];
                        Assert.Equal(expected.Apply(e, answer.Reference), actual.Apply(a, answer.Page));
                        break;
                    }
                    case 6 when requests.Count > 0:
                    {
                        var (e, a) = Take(requests);
                        var notFound = rng.Next(4) == 0;
                        var message = rng.Next(2) == 0 ? null : "Server said no";
                        Assert.Equal(expected.Fail(e, notFound, message), actual.Fail(a, notFound, message));
                        break;
                    }
                    case 7 when expected.CollectionSections is null:
                    {
                        var id = Ids[rng.Next(Ids.Length)];
                        if (rng.Next(3) == 0)
                        {
                            actual.RestoreFlags(id);
                            if (before.Remove(id, out var old)) expected.UpdateCard(old);
                        }
                        else
                        {
                            var flags = new ItemFlags(rng.Next(2) == 0, rng.Next(2) == 0, rng.Next(2) == 0);
                            actual.SetFlags(new(id, flags.InWatchlist, flags.IsFavorite, flags.Played, ClearProgress: false));
                            if (expected.Items.FirstOrDefault(card => card.ContentId == id) is { } card)
                            {
                                before[id] = card;
                                expected.UpdateCard(card with { Flags = flags });
                            }
                        }
                        Assert.Equal(expected.Items.Select(card => card.Flags), Enumerable.Range(0, actual.Count)
                            .Select(index => actual.Cards!.Card(index)!).Select(card => new ItemFlags(card.InWatchlist, card.Favorite, card.Played)));
                        break;
                    }
                    case 8:
                        expected.StopLoading();
                        actual.StopLoading();
                        break;
                }

                AssertSame(expected, actual);
            }
        }

        foreach (var answer in pages.Concat(shelves)) answer.Page.Dispose();

        (CatalogGridRequestReference, GridRequest) Take(List<(CatalogGridRequestReference, GridRequest)> requests)
        {
            var index = rng.Next(requests.Count);
            var request = requests[index];
            requests.RemoveAt(index);
            return request;
        }
    }

    [Fact]
    public void ScopeMatchesReference()
    {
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
