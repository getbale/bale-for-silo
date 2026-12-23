using System.Collections.Concurrent;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

/// <summary>A month on the Calendar page: its cards, and how a shown day gets their art.</summary>
public class CalendarMonthTests
{
    private static readonly DateOnly Day = new(2026, 10, 5);

    /// <summary>
    /// A server with one month, whose <see cref="Day"/> has some movies, each with a poster, and whose details wait until
    /// they are let go.
    /// </summary>
    private sealed class Server : IDisposable
    {
        private const string Items = "/silo/api/v2/catalog/items/";
        private readonly ConcurrentDictionary<string, TaskCompletionSource> _details = new();
        private readonly LoopbackApiServer _server;

        public Server(int movies, int status = 200)
        {
            var releases = Enumerable.Range(0, movies).Select(movie => $$"""{"content_id":"m{{movie}}","type":"movie","title":"Movie {{movie:00}}","poster_url":"/poster.jpg"}""");
            var month = CalendarAnswers.Answer([CalendarAnswers.Bucket(Day, releases)]);
            _server = new(request => CalendarTestSupport.IsCalendar(request) ? (200, month)
                : request.Path.StartsWith(Items, StringComparison.Ordinal) ? (status, """{"type":"movie","backdrop_url":"/wide.jpg"}""") : (404, "{}"))
            {
                Wait = request => request.Path.StartsWith(Items, StringComparison.Ordinal) ? Detail(request.Path[Items.Length..]).Task : Task.CompletedTask,
            };
            Client = CalendarTestSupport.SignedIn(_server);
        }

        public SiloClient Client { get; }

        /// <summary>The movies whose detail was asked for, in that order.</summary>
        public string[] Asked => _server.Requests.Where(request => request.Path.StartsWith(Items, StringComparison.Ordinal))
            .Select(request => request.Path[Items.Length..]).ToArray();

        public Task<CalendarMonth> LoadAsync() => Client.Calendar.LoadMonthAsync(Day, CalendarFilter.All, TimeZoneInfo.Utc, ArtworkWidths.Tv1080);

        public void Answer(string movie) => Detail(movie).TrySetResult();

        /// <summary>Answers everything that is asked for until <paramref name="work"/> is done.</summary>
        public async Task AnswerAllAsync(Task work)
        {
            while (!work.IsCompleted)
            {
                foreach (var movie in Asked) Answer(movie);
                await Task.WhenAny(work, Task.Delay(5));
            }
            await work;
        }

        public async Task AskedForAsync(int count)
        {
            var end = Environment.TickCount64 + 20_000;
            while (Asked.Length < count && Environment.TickCount64 < end) await Task.Delay(5);
            Assert.Equal(count, Asked.Length);
        }

        public void Dispose()
        {
            Client.Dispose();
            _server.Dispose();
        }

        private TaskCompletionSource Detail(string movie) => _details.GetOrAdd(movie, _ => new(TaskCreationOptions.RunContinuationsAsynchronously));
    }

    /// <summary>The kind of art the page would draw on each card of a day.</summary>
    private static string[] Drawn(CalendarMonth month, DateOnly day)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WritePropertyName("cards");
            month.WriteCards(json, day, CalendarTestSupport.English);
            json.WriteEndObject();
        }
        return JsonNode.Parse(stream.ToArray())!["cards"]!.AsArray().Select(card => (string)card!["art"]!["kind"]!).ToArray();
    }

    private static string[] Cards(int covers, int none) => [.. Enumerable.Repeat("cover", covers), .. Enumerable.Repeat("none", none)];

    [Fact]
    public async Task ADayReadsTheArtOfEightCardsAtATimeInItsOrder()
    {
        using var server = new Server(movies: 12);
        using var month = await server.LoadAsync();
        var changes = 0;
        var load = month.LoadArtAsync(Day, () => true, () => Interlocked.Increment(ref changes));

        await server.AskedForAsync(8);
        // A poster would only be replaced a moment later.
        Assert.Equal(Cards(covers: 0, none: 12), Drawn(month, Day));
        Assert.Equal(Enumerable.Range(0, 8).Select(movie => $"m{movie}"), server.Asked.Order(StringComparer.Ordinal));
        server.Answer("m3");
        await server.AskedForAsync(9);
        Assert.Equal("m8", server.Asked[8]);
        Assert.Equal("cover", Drawn(month, Day)[3]);

        await server.AnswerAllAsync(load);
        Assert.Equal((12, 12), (changes, server.Asked.Length));
        Assert.Equal(Cards(covers: 12, none: 0), Drawn(month, Day));
        // The day has everything now.
        await month.LoadArtAsync(Day, () => true, () => Assert.Fail("Nothing was left to read."));
        Assert.Equal(12, server.Asked.Length);
    }

    [Fact]
    public async Task ADayThatWasLeftBeginsNoMoreReadsButKeepsWhatComes()
    {
        using var server = new Server(movies: 12);
        using var month = await server.LoadAsync();
        var isShown = true;
        var load = month.LoadArtAsync(Day, () => isShown, () => { });
        await server.AskedForAsync(8);
        isShown = false;
        await server.AnswerAllAsync(load);
        Assert.Equal(8, server.Asked.Length);
        Assert.Equal(Cards(covers: 8, none: 4), Drawn(month, Day));

        await server.AnswerAllAsync(month.LoadArtAsync(Day, () => true, () => { }));
        Assert.Equal(["m10", "m11", "m8", "m9"], server.Asked[8..].Order(StringComparer.Ordinal));
        Assert.Equal(Cards(covers: 12, none: 0), Drawn(month, Day));
    }

    [Fact]
    public async Task ACardWhoseArtIsOnItsWayIsNotReadAgain()
    {
        using var server = new Server(movies: 2);
        using var month = await server.LoadAsync();
        var changes = 0;
        var load = month.LoadArtAsync(Day, () => true, () => Interlocked.Increment(ref changes));
        await server.AskedForAsync(2);
        // The day is shown once more: this ends before any answer came.
        await month.LoadArtAsync(Day, () => true, () => Assert.Fail("The first showing's reads were still running."));
        await server.AnswerAllAsync(load);
        Assert.Equal((2, 2), (changes, server.Asked.Length));
    }

    [Fact]
    public async Task AnOldMonthsArtNeverReachesTheCardsOfTheMonthReadAfterIt()
    {
        using var server = new Server(movies: 1);
        using var old = await server.LoadAsync();
        var load = old.LoadArtAsync(Day, () => true, () => { });
        await server.AskedForAsync(1);
        using var month = await server.LoadAsync();
        await server.AnswerAllAsync(load);
        Assert.Equal(("cover", "none"), (Drawn(old, Day)[0], Drawn(month, Day)[0]));
        // The session remembers it: the new month asks no server, and one read later has it from the start.
        await month.LoadArtAsync(Day, () => true, () => { });
        using var later = await server.LoadAsync();
        Assert.Equal(("cover", "cover", 1), (Drawn(month, Day)[0], Drawn(later, Day)[0], server.Asked.Length));
    }

    [Fact]
    public async Task ADisposedMonthHasNoCardsAndTakesNoArt()
    {
        using var server = new Server(movies: 1);
        var month = await server.LoadAsync();
        var load = month.LoadArtAsync(Day, () => true, () => Assert.Fail("The month is gone."));
        await server.AskedForAsync(1);
        month.Dispose();
        await server.AnswerAllAsync(load);
        Assert.Empty(Drawn(month, Day));
        Assert.Null(month.Release(Day, 0, CalendarTestSupport.English));
        Assert.Null(month.Find(Day, "m0", 0));
        await month.LoadArtAsync(Day, () => true, () => Assert.Fail("The month is gone."));
        month.Dispose();
        // The picker still marks its days.
        Assert.Equal(1, month.Releases(Day));
    }

    [Fact]
    public async Task ArtThatCannotBeReadLeavesTheCardForTheNextShowing()
    {
        // The server refuses the login, also the renewed one.
        using var server = new Server(movies: 1, status: 401);
        using var month = await server.LoadAsync();
        for (var showing = 0; showing < 2; showing++)
        {
            var before = server.Asked.Length;
            await server.AnswerAllAsync(month.LoadArtAsync(Day, () => true, () => Assert.Fail("There is no art.")));
            Assert.Equal(["none"], Drawn(month, Day));
            Assert.True(server.Asked.Length > before);
        }
    }

    [Fact]
    public async Task ADayOfAnotherMonthHasNothing()
    {
        using var server = new Server(movies: 1);
        using var month = await server.LoadAsync();
        foreach (var day in new[] { Day.AddDays(1), Day.AddMonths(1), Day.AddMonths(-1), Day.AddYears(1) })
        {
            Assert.Equal(0, month.Releases(day));
            Assert.Empty(Drawn(month, day));
            Assert.Null(month.Release(day, 0, CalendarTestSupport.English));
            Assert.Null(month.Find(day, "m0", 0));
            await month.LoadArtAsync(day, () => true, () => Assert.Fail("No cards."));
        }
        Assert.Null(month.Release(Day, -1, CalendarTestSupport.English));
        Assert.Null(month.Release(Day, 1, CalendarTestSupport.English));
        Assert.Equal((0, 0), (month.Find(Day, "m0", 7), month.Find(Day, "gone", 7)));
        Assert.Empty(server.Asked);
    }
}
