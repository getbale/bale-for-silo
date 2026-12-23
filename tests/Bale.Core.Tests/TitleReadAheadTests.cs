using Bale.Core.Detail;

namespace Bale.Core.Tests;

public sealed class TitleReadAheadTests
{
    [Fact]
    public async Task OnlyTheCardFocusRestsOnIsRead()
    {
        var clock = new HandClock();
        var read = new List<int>();
        var ahead = new TitleReadAhead(read.Add, clock);

        // A held direction: three cards, each left before its wait is over.
        var waits = new[] { ahead.RestAsync(0), ahead.RestAsync(1), ahead.RestAsync(2) };
        Assert.Empty(read);
        clock.Fire();
        await Task.WhenAll(waits);

        Assert.Equal([2], read);
        Assert.All(clock.Waits, wait => Assert.Equal(TimeSpan.FromMilliseconds(150), wait));
    }

    [Fact]
    public async Task LeavingTheCardsReadsNothing()
    {
        var clock = new HandClock();
        var read = new List<int>();
        var ahead = new TitleReadAhead(read.Add, clock);

        var wait = ahead.RestAsync(4);
        ahead.Focus(-1);
        clock.Fire();
        await wait;

        Assert.Empty(read);
    }

    /// <summary>What the page then opens with: an episode's page becomes its series' page, so both are here.</summary>
    [Theory]
    [InlineData("movie", new[] { "movie" })]
    [InlineData("episode", new[] { "episode", "series" })]
    public async Task ThePageOpensWithoutAnotherRead(string card, string[] read)
    {
        using var server = Server();
        using var client = GridFeedTests.SignedIn(server);

        await client.Detail.PreloadPageAsync(card);
        Assert.Equal(read, server.Requests.Select(Title));

        foreach (var title in read) Assert.Equal(title, (await client.Detail.GetAsync(title)).ContentId);
        Assert.Equal(read.Length, server.Requests.Length);
    }

    [Fact]
    public async Task AFailedReadIsLeftToThePage()
    {
        using var server = Server();
        using var client = GridFeedTests.SignedIn(server);

        await client.Detail.PreloadPageAsync("gone");
        await Assert.ThrowsAnyAsync<Exception>(() => client.Detail.GetAsync("gone"));

        Assert.Equal(["gone", "gone"], server.Requests.Select(Title));
    }

    private static LoopbackApiServer Server() => new(request => Title(request) switch
    {
        "movie" => (200, """{"content_id":"movie","type":"movie"}"""),
        "episode" => (200, """{"content_id":"episode","type":"episode","series_id":"series","season_number":2}"""),
        "series" => (200, """{"content_id":"series","type":"series"}"""),
        _ => (404, "{}"),
    });

    private static string Title(LoopbackApiRequest request) => request.Path.Split('/')[^1];

    /// <summary>Timers that are over when the test says so.</summary>
    private sealed class HandClock : TimeProvider
    {
        private readonly List<Action> _timers = [];
        public List<TimeSpan> Waits { get; } = [];

        public void Fire()
        {
            foreach (var timer in _timers) timer();
            _timers.Clear();
        }

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            Waits.Add(dueTime);
            _timers.Add(() => callback(state));
            return new HandTimer();
        }

        private sealed class HandTimer : ITimer
        {
            public bool Change(TimeSpan dueTime, TimeSpan period) => true;
            public void Dispose() { }
            public ValueTask DisposeAsync() => default;
        }
    }
}
