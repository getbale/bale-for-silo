using System.Collections.Concurrent;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// The C# side of a title's page: one event at a time, its reads and writes, and the start of the player. What it shows and
/// why is tested in native/bale-core/src/title_page/tests.
/// </summary>
public sealed partial class TitlePageTests
{
    private const string Series = "show";

    [Fact]
    public void APageIsDrawnAsItsPartsCome() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        var view = new View();
        Assert.Null(page.Ids());
        page.Attach(view);
        Assert.Equal("loading series", Assert.Single(view.Shown));

        await view.UntilComplete(page);
        Assert.Equal(EpisodesOf(1, 5), view.Cards("episodes"));
        Assert.Equal(new[] { "other" }, view.Cards("related"));
        // A series opens on its episodes, with the supporting rows after them (their order: title_page/tests/opening.rs).
        Assert.Equal(new[] { "episodes", "related" }, view.Rows());
        page.GoBy(English);
        Assert.Equal("English 5.1 · Subtitles English · 4K", view.Hero("details"));
        Assert.Equal(new TitlePageIds(Series, Series, "1-1"), page.Ids());
        Assert.Equal(new TitlePagePlay("1-1", null), page.Play());
        Assert.Equal("Part 2", page.Card("episodes", "3-2")!.Episode!.Title);
        Assert.Equal("Other", page.Card("related", "other")!.Card!.Title);
        Assert.Equal("All about it", page.Reader()!.Synopsis);
        var more = page.More();
        Assert.Equal(["Audio", "Subtitles", "Version", "Add to Favorites", "Mark Series Watched"], more.Rows.Select(row => row.Label));
        Assert.Equal(3, more.DividerBefore);
        Assert.Equal(new[] { "toggle_favorite", "toggle_watched" }, more.Rows[more.DividerBefore..].Select(row => row.Action));
        Assert.Equal(new Uri?[] { null }, page.Pictures(["gone"]));
        Assert.Null(page.Trailer());
        Assert.Empty(silo.Failures);
    });

    [Fact]
    public void APickedSeasonIsOnScreenAtOnceAndPlaysOnceItIsHere() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        var view = await silo.ShowAsync(page);
        page.Tell(new TitlePageEvent.Chosen(8));
        Assert.Equal(7, view.Row("episodes")!["selected"]!.GetValue<int>());
        Assert.Empty(view.Cards("episodes"));
        Assert.Equal("1-1", page.Play()!.Id);

        await view.UntilComplete(page);
        Assert.Equal(EpisodesOf(4, 8), view.Cards("episodes"));
        Assert.Equal(new TitlePagePlay("8-1", null), page.Play());
        var asked = silo.Asked.Length;
        Assert.Equal("8-1", (await page.LaunchAsync("8-1"))!.Title.ContentId);
        Assert.Equal(asked, silo.Asked.Length);
    });

    /// <summary>PM-Series-11, whose rules are tested in title_page/tests/episode_gaps.rs.</summary>
    [Fact]
    public void EpisodesThatAreNotHereAreInTheRowAndARunOfThemUnfolds() => PageThread.Run(async () =>
    {
        const string Run = "missing:2-3";
        using var silo = new Silo { HasGaps = true };
        using var page = silo.Page(library: "7");
        var view = new View();
        page.Attach(view);
        await view.Until(() => view.Cards("episodes").Contains(Run) && view.Cards("episodes").Contains("1-3"));
        Assert.Null(view.Card("1-3")["gap"]!["missing"]);
        Assert.True(view.Card(Run)["gap"]!["missing"]!.GetValue<bool>());
        Assert.Equal(new TitlePageCard(MissingRun: Run), page.Card("episodes", Run));

        page.Tell(new TitlePageEvent.Unfold(Run));
        Assert.DoesNotContain(Run, view.Cards("episodes"));
        foreach (var episode in new[] { "2-3", "2-4", "2-5", "2-6" })
        {
            Assert.Equal("Missing", view.Card(episode)["gap"]!["heading"]!.GetValue<string>());
            Assert.Null(page.Card("episodes", episode));
        }
        Assert.All(silo.Libraries("/unavailable-episodes"), library => Assert.Equal("7", library));
        Assert.Empty(silo.Failures);
    });

    [Fact]
    public void ARefusedWriteShowsAtOnceAndIsTakenBack() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        var view = await silo.ShowAsync(page);
        silo.Refuse("watchlist/show");
        page.Tell(new TitlePageEvent.Toggle("watchlist"));
        Assert.True(view.IsOn("watchlist"));

        await view.Until(() => !view.IsOn("watchlist"));
        Assert.Equal("Couldn't update that. Try again.", view.Hero("alert"));
        Assert.Equal("Title page: write watchlist", Assert.Single(silo.Failures));
        silo.Refuse("watchlist/show", status: 200);
        page.Tell(new TitlePageEvent.Toggle("watchlist"));
        Assert.Null(view.Hero("alert"));
        Assert.True(view.IsOn("watchlist"));
    });

    [Fact]
    public void AWatchedWriteBringsTheNewStateToThePageAStartAndTheCache() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        var view = await silo.ShowAsync(page);
        Assert.Equal(600, (await page.LaunchAsync("1-1"))!.Title.PlaybackPositionSeconds);
        silo.Language = "fr";
        page.Tell(new TitlePageEvent.Toggle("watched"));
        view.Shown.Clear();
        await view.Until(() => view.Shown.Contains("all"));

        Assert.Equal("all", Assert.Single(view.Shown));
        Assert.All(view.Row("episodes")!["cards"]!.AsArray(), card => Assert.True(card!["watched"]!.GetValue<bool>()));
        Assert.Contains(page.More().Rows, row => row.Label == "Mark Series Unwatched");
        var asked = silo.Asked.Length;
        var playing = (await page.LaunchAsync("1-1"))!.Title;
        Assert.True(playing.Flags.Played);
        Assert.Equal(0, playing.PlaybackPositionSeconds);
        // The viewer may have chosen other tracks since: the language is that from before.
        Assert.Equal("en", ChosenSubtitles(playing));

        Assert.True((await silo.Client.Detail.GetAsync(Series)).Flags.Played);
        Assert.True((await silo.Client.Detail.GetAsync("1-1")).Flags.Played);
        Assert.Equal(asked, silo.Asked.Length);
        Assert.Empty(silo.Failures);
    });

    [Fact]
    public void BackFromThePlayerThePageIsThereAtOnceOnTheNextEpisode() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        await silo.ShowAsync(page);
        page.Tell(new TitlePageEvent.Focus("episodes", "1-1", Column: 0, Slot: 1));
        page.Detach();
        silo.Watch("1-1");

        var view = new View();
        page.Attach(view, changed: true, new SeriesPlaybackReturn(Series, "1-2", 1), started: "1-1");
        Assert.Equal("all", Assert.Single(view.Shown));
        var episodes = view.Row("episodes")!;
        Assert.Equal((1, 1), (episodes["remember"]!.GetValue<int>(), episodes["remember_slot"]!.GetValue<int>()));
        Assert.Equal("""{"section":0,"column":1}""", view.Page!["focus"]!.ToJsonString());
        Assert.Equal("1-2", page.Play()!.Id);
        await view.Until(() => view.Card("1-1")["watched"]!.GetValue<bool>());
        Assert.Empty(silo.Failures);
    });

    /// <summary>A title from the cache answers while the first steps are carried out, and bale_ui tells its focus after each drawing.</summary>
    [Fact]
    public void WhatHappensDuringTheStepsOfAnEventWaitsItsTurn() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        await silo.Client.Detail.GetAsync(Series);
        using var page = silo.Page();
        var view = new View();
        page.Attach(view);
        Assert.Equal(new[] { "loading series", "all" }, view.Shown);

        await view.UntilComplete(page);
        view.Shown.Clear();
        view.Drawn = () =>
        {
            page.Tell(new TitlePageEvent.Focus("episodes", "2-1", Column: 2, Slot: 1));
            Assert.Equal("1-1", page.Play()!.Id);
            view.Drawn = null;
        };
        page.DrawAll();
        Assert.Equal(new[] { "all", "top" }, view.Shown);
        Assert.Equal("2-1", page.Play()!.Id);
        Assert.Empty(silo.Failures);
    });

    [Fact]
    public void WithoutAViewNothingIsDrawnAndWhatComesCounts() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        var title = silo.Hold("catalog/items/show");
        var first = new View();
        page.Attach(first);
        page.Detach();
        title.SetResult();
        await UntilAsync(() => page.Ids() is not null);
        page.DrawAll();
        Assert.Equal("loading series", Assert.Single(first.Shown));
        Assert.Equal("GET catalog/items/show", Assert.Single(silo.Asked));

        var second = new View();
        page.Attach(second);
        Assert.Equal("all", Assert.Single(second.Shown));
        await second.UntilComplete(page);
        Assert.Single(first.Shown);
    });

    /// <summary>Server docs/catalog-api.md "Library-scoped version lists". Titles like it come from every library.</summary>
    [Fact]
    public void APageOpenedFromALibraryReadsEverythingInIt() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        await silo.Client.Detail.GetAsync(Series);
        Assert.Null(Assert.Single(silo.Libraries("catalog/")));
        using var page = silo.Page(library: "7");
        var view = await silo.ShowAsync(page);
        Assert.Equal("7", (await page.LaunchAsync("1-1"))!.Title.LibraryId);
        // The state: the title, the episode Play plays, the seasons and their episodes.
        page.Tell(new TitlePageEvent.Toggle("watched"));
        view.Shown.Clear();
        await view.Until(() => view.Shown.Contains("all"));
        // The one the page knows, and one it has to read.
        foreach (var episode in new[] { "1-1", "2-2" }) Assert.Equal("7", (await page.LaunchAsync(episode))!.Title.LibraryId);

        Assert.Equal(new[] { null, "7", "7" }, silo.Libraries("catalog/items/show"));
        Assert.All(silo.Libraries("catalog/items/1-1").Concat(silo.Libraries("catalog/items/2-2")).Concat(silo.Libraries("catalog/series/")),
            library => Assert.Equal("7", library));
        Assert.Null(Assert.Single(silo.Libraries("recommendations/similar")));
        Assert.Empty(silo.Failures);
    });

    [Fact]
    public void AClosedPageEndsItsReadsButNotItsWrite() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        var page = silo.Page();
        var view = await silo.ShowAsync(page);
        var (season, write) = (silo.Hold("catalog/series/show/seasons/8/episodes"), silo.Hold("favorites/show"));
        page.Tell(new TitlePageEvent.Chosen(8));
        page.Tell(new TitlePageEvent.Toggle("favorite"));
        view.Shown.Clear();
        page.Dispose();
        page.Tell(new TitlePageEvent.Info());
        page.DrawAll();
        season.SetResult();
        write.SetResult();
        // The write drops the title from the cache once it has its answer.
        await UntilAsync(() =>
        {
            silo.Client.Detail.Preload(Series);
            return silo.Asked.Count(asked => asked == "GET catalog/items/show") == 2;
        });
        Assert.Contains("PUT favorites/show", silo.Asked);
        Assert.Empty(view.Shown);
        Assert.Empty(silo.Failures);
    });

    [Theory]
    [InlineData(404, "This title isn't available anymore.", "not-found")]
    [InlineData(500, "Down for repairs", "failed")]
    public void ATitleThatCannotBeReadSaysWhyAndIsReadAgain(int status, string message, string state) => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        silo.Refuse("catalog/items/show", status);
        var view = new View();
        page.Attach(view);
        await view.Until(() => view.Shown.Count > 1);
        Assert.Equal(new[] { "loading series", "error: " + message }, view.Shown);
        Assert.Equal(state, page.Progress().State);
        Assert.Equal("Title page: read title", Assert.Single(silo.Failures));

        silo.Refuse("catalog/items/show", status: 200);
        page.Retry();
        await view.UntilComplete(page);
        Assert.Equal("loading series", view.Shown[2]);
    });

    /// <summary>A release in the Calendar opens its series there, also when that is only read the second time.</summary>
    [Fact]
    public void ASeriesOpensOnTheEpisodeItWasOpenedWith() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page(season: 4, episode: "4-2");
        silo.Refuse("catalog/items/show");
        var view = new View();
        page.Attach(view);
        await view.Until(() => view.Shown.Count > 1);
        silo.Refuse("catalog/items/show", status: 200);
        page.Retry();
        await view.UntilComplete(page);
        Assert.Equal(("4-2", 3), (page.Play()!.Id, view.Row("episodes")!["selected"]!.GetValue<int>()));
        Assert.Equal(EpisodesOf(2, 6), view.Cards("episodes"));
    });

    [Fact]
    public void AViewThatFailsMissesOneDrawing() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        var view = await silo.ShowAsync(page);
        view.Drawn = () => throw new InvalidOperationException("Lost its window.");
        page.DrawAll();
        view.Drawn = null;
        Assert.Equal("Title page", Assert.Single(silo.Failures));
        page.Tell(new TitlePageEvent.Focus("episodes", "1-2", Column: 1));
        Assert.Equal("top", view.Shown[^1]);
    });

    /// <summary>What was read before a change may be old, whatever the cache has dropped for it.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task ANewStateIsCachedUnlessTheCacheHasForgottenSomethingSince(bool hasForgotten)
    {
        using var silo = new Silo();
        var feed = silo.Client.Detail;
        var answer = silo.Hold("catalog/items/show");
        var read = feed.StateAsync(Series, Series, "1-1", [1], null, CancellationToken.None);
        if (hasForgotten) feed.Forget("film");
        answer.SetResult();
        (await read).Dispose();

        var asked = silo.Asked.Length;
        foreach (var id in new[] { Series, "1-1" }) Assert.Equal(id, (await feed.GetAsync(id)).ContentId);
        Assert.Equal(hasForgotten ? new[] { "GET catalog/items/show", "GET catalog/items/1-1" } : [], silo.Asked[asked..]);
    }

    /// <summary>The server of a test runs on its page's thread too, and has connections to close after the test.</summary>
    [Fact]
    public async Task WhatComesToAPagesThreadAfterItsTestGoesOn()
    {
        var (isOver, wentOn) = (new TaskCompletionSource(), new TaskCompletionSource());
        async Task GoOnAsync()
        {
            await isOver.Task;
            wentOn.SetResult();
        }
        PageThread.Run(() =>
        {
            _ = GoOnAsync();
            return Task.CompletedTask;
        });
        isOver.SetResult();
        await wentOn.Task.WaitAsync(TimeSpan.FromSeconds(10));
    }

    /// <summary>For what no view is told.</summary>
    internal static async Task UntilAsync(Func<bool> isSo)
    {
        for (var end = DateTime.UtcNow + TimeSpan.FromSeconds(30); !isSo(); await Task.Delay(1)) Assert.True(DateTime.UtcNow < end);
    }

    /// <summary>Both episodes of each of these seasons.</summary>
    private static IEnumerable<string> EpisodesOf(int first, int last) =>
        Enumerable.Range(first, last - first + 1).SelectMany(season => new[] { $"{season}-1", $"{season}-2" });

    /// <summary>The app's UI thread: what was awaited goes on here, one after the other.</summary>
    internal sealed class PageThread : SynchronizationContext
    {
        private readonly BlockingCollection<(SendOrPostCallback Work, object? State)> _posted = new();

        public static void Run(Func<Task> test)
        {
            var (before, thread) = (Current, new PageThread());
            SetSynchronizationContext(thread);
            try
            {
                var running = test();
                // The last thing the loop waits for.
                running.ContinueWith(_ => thread.Post(_ => { }, null), TaskScheduler.Default);
                while (!running.IsCompleted)
                {
                    var (work, state) = thread._posted.Take();
                    work(state);
                }
                running.GetAwaiter().GetResult();
            }
            finally
            {
                SetSynchronizationContext(before);
                thread.End();
            }
        }

        public override void Post(SendOrPostCallback work, object? state)
        {
            lock (_posted)
            {
                if (!_posted.IsAddingCompleted)
                {
                    _posted.Add((work, state));
                    return;
                }
            }
            base.Post(work, state);
        }

        /// <summary>
        /// What comes after the test goes on elsewhere. Its server would otherwise keep the connections it has, and the calls
        /// that wait on them would run on into other tests.
        /// </summary>
        private void End()
        {
            lock (_posted) _posted.CompleteAdding();
            foreach (var (work, state) in _posted.GetConsumingEnumerable()) base.Post(work, state);
        }
    }

    /// <summary>Takes down what it is told to show.</summary>
    internal sealed class View : ITitlePageView
    {
        private TaskCompletionSource _next = Next();
        private bool _isDrawing;

        public List<string> Shown { get; } = [];

        /// <summary>The last whole drawing.</summary>
        public JsonNode? Page { get; private set; }

        /// <summary>Its hero and buttons, or newer ones.</summary>
        private JsonNode? Top { get; set; }

        /// <summary>What the view does before it returns from a drawing.</summary>
        public Action? Drawn { get; set; }

        public TitlePageLook Look() => new(LayoutTokens.Xbox, 1.5, Overlays: null);

        public void DrawAll(ReadOnlySpan<byte> drawing)
        {
            Page = Top = JsonNode.Parse(drawing);
            Show("all");
        }

        public void DrawTop(ReadOnlySpan<byte> drawing)
        {
            Top = JsonNode.Parse(drawing);
            Show("top");
        }

        public void ShowLoading(string shape) => Show("loading " + shape);

        public void ShowError(string message) => Show("error: " + message);

        private void Show(string what)
        {
            if (_isDrawing) throw new InvalidOperationException("A drawing within a drawing.");
            _isDrawing = true;
            Shown.Add(what);
            try
            {
                Drawn?.Invoke();
            }
            finally
            {
                _isDrawing = false;
            }
            var shown = _next;
            _next = Next();
            shown.SetResult();
        }

        /// <summary>The test goes on after the event that draws, not in the middle of it.</summary>
        private static TaskCompletionSource Next() => new(TaskCreationOptions.RunContinuationsAsynchronously);

        public async Task Until(Func<bool> isShown)
        {
            while (!isShown()) await _next.Task.WaitAsync(TimeSpan.FromSeconds(30));
        }

        /// <summary>Until every part of the page is here: the seasons around the shown one, Play's own title, the rows.</summary>
        public Task UntilComplete(TitlePage page) => Until(() => Cards("related").Length > 0 && Cards("episodes").Length == 10
            && page.Progress() is { SeasonsRead: true, PlayLoading: false });

        public string[] Rows() => Page!["sections"]!.AsArray().Select(section => section!["kind"]!.GetValue<string>()).ToArray();

        public JsonNode? Row(string kind) => Page?["sections"]!.AsArray().FirstOrDefault(section => section!["kind"]!.GetValue<string>() == kind);

        public string[] Cards(string row) => Row(row)?["cards"]!.AsArray().Select(card => card!["id"]!.GetValue<string>()).ToArray() ?? [];

        public JsonNode Card(string episode) => Row("episodes")!["cards"]!.AsArray().Single(card => card!["id"]!.GetValue<string>() == episode)!;

        public string? Hero(string text) => Top!["hero"]![text]?.GetValue<string>();

        public bool IsOn(string action) => Top!["actions"]!.AsArray().Single(button => button!["kind"]!.GetValue<string>() == action)!["on"]!.GetValue<bool>();
    }

    /// <summary>What Auto goes by for a viewer who speaks English and always reads along.</summary>
    internal static readonly AutoTracks English = new("en", new("en", "always"), new(["aac", "eac3"]));

    /// <summary>The subtitle language that <paramref name="episode"/> says is chosen, by the track of its file "f" a start takes for it.</summary>
    internal static string ChosenSubtitles(ItemDetail episode) =>
        episode.Files.Launch(English, "f").SubtitleIndex switch { 0 => "fr", 1 => "en", 2 => "de", var other => $"{other}" };

    /// <summary>A server with a series of eight seasons of two episodes ("2-1" is the first of the second), which knows what was watched.</summary>
    internal sealed class Silo : IDisposable
    {
        /// <summary>Each episode's: the one Auto plays, and a smaller one.</summary>
        private const string Files = """
            {"file_id":"f","resolution":"2160p",
             "audio_tracks":[{"language":"eng","codec":"eac3","layout":"5.1","default":true},{"language":"jpn","codec":"aac","channels":2}],
             "subtitle_tracks":[{"index":10,"language":"eng","codec":"srt"},{"index":11,"language":"ger","codec":"srt"},
               {"index":0,"language":"fre","codec":"srt","title":"SDH","external":true}]},
            {"file_id":"g","resolution":"1080p"}
            """;

        private readonly LoopbackApiServer _server;
        private readonly ConcurrentDictionary<string, bool> _watched = new();
        // By path, without its first part.
        private readonly ConcurrentDictionary<string, int> _statuses = new();
        private readonly ConcurrentDictionary<string, TaskCompletionSource> _held = new();
        private readonly ConcurrentQueue<string> _failures = new();

        public Silo()
        {
            // Waiting must not hold the page's thread, on which the server runs as well.
            _server = new(Answer) { Wait = request => _held.TryGetValue(Path(request), out var held) ? held.Task : Task.CompletedTask };
            Client = GridFeedTests.SignedIn(_server);
        }

        public SiloClient Client { get; }

        /// <summary>The subtitle language every title says is chosen: "en", "de" or "fr" (<see cref="ChosenSubtitles"/>).</summary>
        public string Language { get; set; } = "en";

        /// <summary>The first season has an episode to come, and four of the second are missing.</summary>
        public bool HasGaps { get; init; }

        /// <summary>What the page logged.</summary>
        public string[] Failures => _failures.ToArray();

        public string[] Asked => _server.Requests.Select(request => $"{request.Method} {Path(request)}").ToArray();

        /// <summary>What the last request to this path sent.</summary>
        public JsonElement Sent(string path) => JsonElement.Parse(_server.Requests.Last(request => Path(request) == path).Body);

        /// <summary>The library that each request to a path with this in it names; null for one that names none.</summary>
        public string?[] Libraries(string path) => _server.Requests.Where(request => Path(request).Contains(path, StringComparison.Ordinal))
            .Select(request => request.Query.GetValueOrDefault("library_id")).ToArray();

        public TitlePage Page(long? season = null, string? episode = null, string? library = null) =>
            new(Client, Series, "series", (what, _) => _failures.Enqueue(what), season, episode, library);

        /// <summary>The page on a view, with all its parts.</summary>
        public async Task<View> ShowAsync(TitlePage page)
        {
            var view = new View();
            page.Attach(view);
            await view.UntilComplete(page);
            return view;
        }

        public void Refuse(string path, int status = 500) => _statuses[path] = status;

        /// <summary>No answer from this path before the task is done.</summary>
        public TaskCompletionSource Hold(string path) => _held[path] = new(TaskCreationOptions.RunContinuationsAsynchronously);

        public void Watch(string id)
        {
            foreach (var episode in EpisodesOf(1, 8).Where(episode => id is Series || id == episode)) _watched[episode] = true;
        }

        private static string Path(LoopbackApiRequest request) => request.Path["/api/v2/".Length..];

        private (int Status, string Json)? Answer(LoopbackApiRequest request)
        {
            var path = Path(request);
            if (_statuses.TryGetValue(path, out var status) && status != 200) return (status, """{"title":"Down for repairs"}""");
            if (request.Method == "POST" && path.StartsWith("watched/", StringComparison.Ordinal)) Watch(path["watched/".Length..]);
            return (200, path.Split('/') switch
            {
                ["catalog", "items", Series] => Titled(Series, "series", EpisodesOf(1, 8).All(_watched.ContainsKey),
                    """ "title":"Show","overview":"All about it","play_season_number":1 """),
                ["catalog", "items", var episode] => Titled(episode, "episode", _watched.ContainsKey(episode), $$"""
                    "title":"Part","series_id":"show","season_number":{{episode[0]}},"versions":[{{Files}}],"user_data":{{Progress(episode)}}
                    """),
                ["catalog", "items", "s-1", "unavailable-episodes"] when HasGaps => Items([Gap(1, 3, "2999-01-01")]),
                ["catalog", "items", "s-2", "unavailable-episodes"] when HasGaps => Items(new[] { 3, 4, 5, 6 }.Select(number => Gap(2, number, "2024-10-04"))),
                ["catalog", "series", Series, "seasons"] => Items(Enumerable.Range(1, 8).Select(season =>
                    $$"""{"content_id":"s-{{season}}","season_number":{{season}},"episode_count":2}""")),
                ["catalog", "series", Series, "seasons", var season, "episodes"] => Items(new[] { 1, 2 }.Select(number =>
                    $$"""{"content_id":"{{season}}-{{number}}","episode_number":{{number}},"title":"Part {{number}}","user_data":{{Progress($"{season}-{number}")}}}""")),
                ["recommendations", "similar", _] => Items(["""{"content_id":"other","type":"series","title":"Other"}"""]),
                _ => "{}",
            });
        }

        private string Titled(string id, string type, bool isWatched, string members) =>
            $$"""{"content_id":"{{id}}","type":"{{type}}","effective_subtitle_language":"{{Language}}","user_state":{"played":{{Json(isWatched)}}},{{members}}}""";

        private static string Gap(int season, int number, string airDate) =>
            $$"""{"content_id":"{{season}}-{{number}}","episode_number":{{number}},"title":"Part {{number}}","air_date":"{{airDate}}"}""";

        /// <summary>Half of it was played, unless all was.</summary>
        private string Progress(string episode) => _watched.ContainsKey(episode) ? """{"played":true,"position_seconds":0,"duration_seconds":1200}"""
            : """{"played":false,"position_seconds":600,"duration_seconds":1200}""";

        private static string Json(bool value) => value ? "true" : "false";

        private static string Items(IEnumerable<string> items) => $$"""{"items":[{{string.Join(',', items)}}]}""";

        public void Dispose()
        {
            foreach (var held in _held.Values) held.TrySetResult();
            Client.Dispose();
            _server.Dispose();
        }
    }
}
