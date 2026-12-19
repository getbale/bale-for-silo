using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Requests;
using Original = Bale.Core.Tests.Reference.Requests;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed slice 22 (<see cref="RequestPresentation"/>, <see cref="RequestDetailState"/>)
/// against the C# originals in <c>Reference/Request*Reference.cs</c> (docs/rust-port.md).
/// </summary>
public class RustPortRequestsDifferentialTests
{
    private static readonly string?[] States =
    [
        null, "", " ", "pending", "approved", "processing", "partially_available", "available", "declined", "failed", "cancelled",
        "completed", "downloading", "queued", "active", "future", "Pending", " pending", "İ",
    ];

    private static readonly string?[] Reasons =
    [
        null, "", " \u00a0", "already_requested", " already_available ", "quota_exceeded", "limit_reached", "requests_disabled",
        "blocked", "requesting_blocked", "validation_failed", "invalid_state", "not_found", "request_unconfirmed", "new_token_2",
        "new_token\n", "new\ntoken", "disk full", "ı x", "istanbul is full", "ß sharp", "éa", "e\u0301a", "😀 x", "ǆ x", "٣", "\u0085x y\u2003",
        "already_Requested", "a-b", "\u200bx", "\0x",
    ];

    private static readonly string?[] Types =
        [null, "", "movie", "series", "audiobook", "audiobooks", "ebook", " MOVIE ", "Series", "SERİES", "\u2003series\n", "person", "movıe"];

    private static readonly string?[] Texts = [null, "", " ", "A", "B name", "😀", "İ", "e\u0301", "a \"quoted\" <b>\u2028", "4K", "1080p", "\t"];

    private static T Pick<T>(Random random, IReadOnlyList<T> values) => values[random.Next(values.Count)];
    private static bool? Flag(Random random) => random.Next(3) switch { 0 => null, 1 => true, _ => false };

    private static List<RequestTarget>? Targets(Random random) => random.Next(5) == 0 ? null
        : Enumerable.Range(0, random.Next(4)).Select(_ => new RequestTarget { Quality = Pick(random, Texts), Status = Pick(random, States) }).ToList();

    private static MediaRequest Record(Random random) => new()
    {
        Id = random.Next(5) switch { 0 => null, 1 => "", 2 => "b", _ => "a" },
        MediaType = random.Next(2) == 0 ? "movie" : Pick(random, Types), TmdbId = random.Next(4) == 0 ? null : random.NextInt64(),
        Title = Pick(random, Texts), Overview = Pick(random, Texts), PosterPath = random.Next(2) == 0 ? "/p.jpg" : "file:///x",
        State = Pick(random, States), Status = Pick(random, States),
        Outcome = random.Next(2) == 0 ? "active" : Pick(random, States), OutcomeReason = Pick(random, Reasons), LastError = Pick(random, Reasons),
        Targets = Targets(random), LibraryContentId = Pick(random, Texts), Year = random.Next(3) == 0 ? null : 2026,
        // Few distinct instants, some of them in another offset, so equal times are common.
        CreatedAt = random.Next(4) == 0 ? null
            : new DateTimeOffset(2026, 11, 2, 12, 0, 0, TimeSpan.Zero).AddTicks(random.Next(4)).ToOffset(TimeSpan.FromHours(random.Next(-9, 9))),
    };

    private static RequestMediaState? Request(Random random) => random.Next(5) == 0 ? null : new()
    {
        State = random.Next(2) == 0 ? null : Pick(random, States), Status = random.Next(2) == 0 ? null : Pick(random, States),
        Reason = random.Next(2) == 0 ? "already_requested" : Pick(random, Reasons), Requestable = Flag(random),
        RequestedByViewer = Flag(random), RequestId = random.Next(3) switch { 0 => null, 1 => "a", _ => "b" }, Following = Flag(random),
    };

    private static string? Availability(Random random) => random.Next(3) == 0 ? "available" : Pick(random, States);

    private static RequestMediaResult Result(Random random) => new()
    {
        MediaType = random.Next(3) > 0 ? Pick(random, ["movie", "series"]) : Pick(random, Types),
        TmdbId = random.Next(6) == 0 ? null : random.Next(5), Title = Pick(random, Texts), Availability = Availability(random),
        Request = Request(random), LibraryContentId = Pick(random, Texts), VoteAverage = random.NextDouble() * 10,
    };

    private static List<RequestMediaResult>? Results(Random random) =>
        random.Next(6) == 0 ? null : Enumerable.Range(0, random.Next(6)).Select(_ => Result(random)).ToList();

    private static DiscoverSectionCollection Discover(Random random)
    {
        string?[] keys = ["trending_movies", "trending_series", "popular_movies", "popular_series", "İ", "", null];
        return new()
        {
            Items = random.Next(8) == 0 ? null : Enumerable.Range(0, random.Next(7)).Select(_ => new DiscoverSection
            {
                Key = Pick(random, keys), Title = Pick(random, Texts), Results = Results(random),
            }).ToList(),
            RowOrder = random.Next(2) == 0 ? null : Enumerable.Range(0, random.Next(6)).Select(_ => new DiscoverRowRef
            {
                Key = Pick(random, keys), Type = Pick(random, [null, "tmdb_chart", "tmdb_list", "studios", "networks", "genres", "Genres"]),
            }).ToList(),
        };
    }

    // Both sides' records have the same names and members, so their text compares every value.
    private static string Show(object? value) => value?.ToString() ?? "null";
    private static string ShowTitle(object title) => title switch
    {
        RequestTitle own => $"{own} {own.Progress?.DetailTitle}",
        Original.RequestTitle original => $"{original} {original.Progress?.DetailTitle}",
        _ => throw new ArgumentException("not a title"),
    };

    [Fact]
    public void ProgressMatchesForEveryStateStatusAndOutcome()
    {
        foreach (var state in States)
            foreach (var status in States)
                foreach (var outcome in States)
                {
                    var reason = Reasons[((state?.Length ?? 0) * 7 + (status?.Length ?? 0) * 3 + (outcome?.Length ?? 0)) % Reasons.Length];
                    Assert.Equal(Show(Original.RequestPresentation.Progress(state, status, outcome, reason)),
                        Show(RequestPresentation.Progress(state, status, outcome, reason)));
                }
    }

    [Fact]
    public void RecordAndTitleRulesMatch()
    {
        var random = new Random(22);
        for (var i = 0; i < 2500; i++)
        {
            var record = Record(random);
            Assert.Equal(Show(Original.RequestPresentation.Progress(record)), Show(RequestPresentation.Progress(record)));
            Assert.Equal(Original.RequestPresentation.IsRemovableFailure(record), RequestPresentation.IsRemovableFailure(record));
            Assert.Equal(Original.RequestPresentation.QualitySummary(record.Targets), RequestPresentation.QualitySummary(record.Targets));
            var (availability, request) = (Availability(random), Request(random));
            Assert.Equal(Show(Original.RequestPresentation.Progress(availability, request)), Show(RequestPresentation.Progress(availability, request)));
        }
    }

    [Theory]
    [InlineData("en-US")]
    [InlineData("tr-TR")]
    public void TypesAndReasonsMatchInTheCurrentCulture(string culture)
    {
        var before = CultureInfo.CurrentCulture;
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo(culture);
        try
        {
            foreach (var type in Types.Concat(Texts))
            {
                Assert.Equal(Original.RequestPresentation.Supports(type), RequestPresentation.Supports(type));
                Assert.Equal(Original.RequestPresentation.CanRequest(type), RequestPresentation.CanRequest(type));
                if (type is not null) Assert.Equal(Original.RequestPresentation.MediaTypeLabel(type), RequestPresentation.MediaTypeLabel(type));
            }
            foreach (var reason in Reasons)
            {
                Assert.Equal(Original.RequestPresentation.ReasonCopy(reason), RequestPresentation.ReasonCopy(reason));
                foreach (var display in Enum.GetValues<RequestDisplay>())
                {
                    Assert.Equal(new Original.RequestProgress((Original.RequestDisplay)(int)display, 1, 1, "s", "İ 😀", reason).DetailTitle,
                        new RequestProgress(display, 1, 1, "s", "İ 😀", reason).DetailTitle);
                }
            }
        }
        finally { CultureInfo.CurrentCulture = before; }
    }

    [Fact]
    public void RowsMatchAndKeepTheRecordsByReference()
    {
        var random = new Random(2201);
        for (var i = 0; i < 1500; i++)
        {
            var mine = Enumerable.Range(0, random.Next(12)).Select(_ => Record(random)).ToArray();
            var discover = Discover(random);
            var expected = Original.RequestPresentation.Rows(mine, discover);
            var actual = RequestPresentation.Rows(mine, discover);
            Assert.Equal(expected.Select(row => (row.Key, row.Title, row.Eyebrow)), actual.Select(row => (row.Key, row.Title, row.Eyebrow)));
            for (var row = 0; row < expected.Count; row++)
            {
                Assert.Equal(expected[row].Items.Select(ShowTitle), actual[row].Items.Select(ShowTitle));
                Assert.All(expected[row].Items.Zip(actual[row].Items), pair => Assert.Same(pair.First.Record, pair.Second.Record));
            }
        }
    }

    private static RequestMediaDetail Detail(Random random) => new()
    {
        Availability = Availability(random), Request = Request(random), LibraryContentId = Pick(random, Texts),
        Director = random.Next(2) == 0 ? null : Pick(random, Texts),
        Creators = random.Next(3) == 0 ? null : Enumerable.Range(0, random.Next(4)).Select(_ => Pick(random, Texts)!).ToList(),
        Recommendations = Results(random),
    };

    private static void AssertSame(Original.RequestDetailState expected, RequestDetailState actual)
    {
        Assert.Same(expected.EndedRequest, actual.EndedRequest);
        Assert.Equal(Show(expected.Progress), Show(actual.Progress));
        Assert.Equal(expected.LibraryItemToOpen, actual.LibraryItemToOpen);
        Assert.Equal((int)expected.PrimaryAction, (int)actual.PrimaryAction);
        Assert.Equal(expected.PrimaryTitle, actual.PrimaryTitle);
        Assert.Equal(expected.CanCancel, actual.CanCancel);
        Assert.Equal(expected.CanFollow, actual.CanFollow);
        Assert.Equal(expected.IsFollowing, actual.IsFollowing);
        Assert.Equal(expected.Actions.Select(Show), actual.Actions.Select(Show));
        Assert.Equal(expected.RequestFacts, actual.RequestFacts);
        Assert.Equal(expected.DetailsLine, actual.DetailsLine);
        Assert.Equal(expected.LandingDetailsLine(), actual.LandingDetailsLine());
        Assert.Equal(expected.Quality, actual.Quality);
        Assert.Equal(expected.Credit, actual.Credit);
        Assert.Equal(expected.RequestedDay, actual.RequestedDay);
    }

    [Fact]
    public void DetailStateMatches()
    {
        var random = new Random(2202);
        for (var i = 0; i < 4000; i++)
        {
            var (detail, record) = (Detail(random), random.Next(4) == 0 ? null : Record(random));
            bool Set() => random.Next(4) == 0;
            var (follow, submitting, cancelling, unconfirmed, cancel) = (!Set(), Set(), Set(), Set(), Set());
            var expected = new Original.RequestDetailState(detail, record, follow, submitting, cancelling, unconfirmed, cancel);
            var actual = new RequestDetailState(detail, record, follow, submitting, cancelling, unconfirmed, cancel);
            AssertSame(expected, actual);
            if (i % 8 == 0) Assert.Equal(expected.Recommendations.Select(ShowTitle), actual.Recommendations.Select(ShowTitle));
        }
    }

    [Fact]
    public void DetailStateFollowsEveryChangeOfTheModelsItHolds()
    {
        var random = new Random(2203);
        for (var i = 0; i < 100; i++)
        {
            var (detail, record) = (Detail(random), Record(random));
            detail.Request ??= new();
            record.Targets = [new() { Quality = "4K", Status = "queued" }];
            detail.Creators = ["A", "B", "C"];
            var expected = new Original.RequestDetailState(detail, record, true);
            var actual = new RequestDetailState(detail, record, true);
            Action[] changes =
            [
                () => detail.Availability = Availability(random), () => detail.LibraryContentId = Pick(random, Texts),
                () => detail.Director = Pick(random, Texts), () => detail.Creators[1] = "D", () => detail.Creators.RemoveAt(0),
                () => detail.Request.State = Pick(random, States), () => detail.Request.Status = Pick(random, States),
                () => detail.Request.Reason = Pick(random, Reasons), () => detail.Request.Requestable = Flag(random),
                () => detail.Request.RequestedByViewer = Flag(random), () => detail.Request.RequestId = record.Id,
                () => detail.Request.Following = Flag(random), () => record.Id = "c", () => record.State = Pick(random, States),
                () => record.Status = Pick(random, States), () => record.Outcome = "active", () => record.OutcomeReason = Pick(random, Reasons),
                () => record.LastError = Pick(random, Reasons), () => record.CreatedAt = record.CreatedAt?.AddDays(3),
                () => record.Targets[0].Quality = "8K", () => record.Targets[0].Status = "completed",
                () => record.Targets.Add(new() { Quality = "720p", Status = "failed" }), () => detail.Request = new(),
            ];
            random.Shuffle(changes);
            AssertSame(expected, actual);
            foreach (var change in changes)
            {
                // Replacing the request leaves the closures above writing to the new one, as the state reads it.
                change();
                AssertSame(expected, actual);
            }
        }
    }

    [Fact]
    public void ASnapshotIsReusedPerInstanceAndLeavesEqualityAndCopiesAlone()
    {
        var detail = RequestPresentationTests.Detail();
        var record = new MediaRequest { Id = "own", State = "pending", Outcome = "active" };
        var state = new RequestDetailState(detail, record, true);
        var twin = new RequestDetailState(detail, record, true);
        var hash = state.GetHashCode();

        Assert.Same(state.Actions, state.Actions);
        Assert.Same(state.Progress, state.Progress);
        Assert.Equal(twin, state);
        Assert.Equal(hash, state.GetHashCode());

        // Each copy decides for itself, whether or not the original or the copy was read first.
        var submitting = state with { IsSubmitting = true };
        Assert.Equal("Requesting…", submitting.PrimaryTitle);
        Assert.Equal("Requested · Pending", state.PrimaryTitle);
        Assert.Equal("Requested · Pending", (submitting with { IsSubmitting = false }).PrimaryTitle);
        Assert.False((state with { IsCancelling = true }).CanCancel);
        Assert.True(state.CanCancel);
        Assert.Equal("Request", (state with { Record = null }).PrimaryTitle);
        Assert.NotSame(state.Actions, (state with { }).Actions);
        Assert.Equal(state, state with { });
    }
}
