using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Tests.Reference;
using Microsoft.Kiota.Abstractions;
using static Bale.Core.Tests.GridFeedTests;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// What a title's page reads, in Rust (native/bale-core/src/title_calls.rs), against the C# it replaces
/// (<see cref="TitleLoaderReference"/>): one server answers both, and requests, results and failures must be the same.
/// </summary>
public sealed partial class TitleFeedTests
{
    /// <summary>A title with its files written out: the comparison sees every field of both.</summary>
    private sealed record Loaded(ItemDetail Title, string[] Versions, string[] PlaybackVariants)
    {
        public static async Task<Loaded> Of(Task<ItemDetail> load) => await load is var title
            ? new(title, title.Versions.Select(Json).ToArray(), title.PlaybackVariants.Select(Json).ToArray()) : null!;
    }

    private static Task<Loaded?> SameTitleAsync(LoopbackApiServer server, SiloClient old, SiloClient client, string id) =>
        SameCallAsync(server, old, client, c => Loaded.Of(TitleLoaderReference.Of(c).LoadAsync(id)), c => Loaded.Of(c.Detail.LoadAsync(id)));

    private static async Task<ItemDetail?> SameTitleAsync(string json, int status = 200, string id = "m")
    {
        using var server = new LoopbackApiServer(_ => (status, json));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        return (await SameTitleAsync(server, old, client, id))?.Title;
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(3)]
    [InlineData(4)]
    public async Task RandomTitlesAreTheSame(int seed)
    {
        var answers = new CatalogAnswerGenerator(new Random(50_000 + seed));
        var json = "";
        using var server = new LoopbackApiServer(_ => (200, json));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        for (var i = 0; i < 400; i++)
        {
            json = answers.Title();
            await SameTitleAsync(server, old, client, answers.Pick("m", "a b/c?d=é&%41", "series:show", "-_.~!'()*"));
        }
    }

    private static Task<IReadOnlyList<SeasonChoice>?> SameSeasonsAsync(LoopbackApiServer server, SiloClient old, SiloClient client, string series) =>
        SameCallAsync(server, old, client, c => TitleLoaderReference.Of(c).SeasonsAsync(series), c => c.Detail.SeasonsAsync(series));

    private static Task<IReadOnlyList<EpisodeCard>?> SameEpisodesAsync(LoopbackApiServer server, SiloClient old, SiloClient client,
        string series, long season) => SameCallAsync(server, old, client, c => TitleLoaderReference.Of(c).EpisodesAsync(series, season),
        c => c.Detail.EpisodesAsync(series, season));

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public async Task RandomSeasonsAndEpisodesAreTheSame(int seed)
    {
        var answers = new CatalogAnswerGenerator(new Random(60_000 + seed));
        var json = "";
        using var server = new LoopbackApiServer(_ => (200, json));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        for (var i = 0; i < 400; i++)
        {
            var series = answers.Pick("show", "a b/c?d=é&%41", "series:show");
            json = answers.Seasons();
            await SameSeasonsAsync(server, old, client, series);
            json = answers.Episodes();
            await SameEpisodesAsync(server, old, client, series, answers.Pick(0, 1, 12, -1, long.MaxValue, long.MinValue));
        }
    }

    [Fact]
    public async Task ASeriesWithoutSeasonsOrThatCannotBeReadIsTheSame()
    {
        foreach (var (status, json) in new[] { (200, "{}"), (200, "null"), (200, "[]"), (200, ""), (200, """{"items":null}"""), (200, """{"items":[]}"""),
            (404, """{"title":"Not found","detail":"No such series"}"""), (500, """{"title":"Down"}""") })
        {
            using var server = new LoopbackApiServer(_ => (status, json));
            using var old = SignedIn(server);
            using var client = SignedIn(server);
            var seasons = await SameSeasonsAsync(server, old, client, "show");
            var episodes = await SameEpisodesAsync(server, old, client, "show", 1);
            Assert.Equal((status == 200 ? 0 : null, status == 200 ? 0 : null), (seasons?.Count, episodes?.Count));
        }
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("null")]
    [InlineData("[]")]
    [InlineData("""{"type":"movie","title":null,"ratings":null,"cast":null,"versions":null}""")]
    [InlineData("""{"type":"episode","title":"Pilot","series_title":"","backdrop_url":"/still.jpg","season_number":-1,"episode_number":-1}""")]
    [InlineData("""{"type":"Series","year":1997,"season_count":1,"runtime":61,"cast":[{"name":"A"}]}""")]
    [InlineData("""{"type":"movie","rating_imdb":0.04,"rating_tmdb":9.95}""")]
    [InlineData("""{"type":"movie","title":"first","title":"last","title":null}""")]
    public async Task SmallAnswersAreTheSame(string json) => await SameTitleAsync(json);

    [Fact]
    public async Task ARefusalKeepsTheServersWords() =>
        Assert.Null(await SameTitleAsync("""{"title":"Not found","detail":"No such title"}""", 404));

    [Fact]
    public async Task AnAnswerWithoutATitleIsAnError()
    {
        await Assert.ThrowsAsync<InvalidDataException>(() => LoadedAsync(""));
        foreach (var broken in new[] { "oops", """{"type":"movie" """ }) await Assert.ThrowsAnyAsync<JsonException>(() => LoadedAsync(broken));
    }

    /// <summary>A character in words that .NET's title case treats by what is around it.</summary>
    private static IEnumerable<string> Words(string c) => [c + "aA", "a" + c + "A", "A" + c + "B", c];

    [Fact]
    public async Task EveryCharacterIsTitleCasedAsInDotNet()
    {
        // Rust may know letters that are newer than .NET's tables.
        var types = Enumerable.Range(0, 0x30000).Where(Rune.IsValid).Select(c => new Rune(c))
            .Where(c => Rune.GetUnicodeCategory(c) != UnicodeCategory.OtherNotAssigned).SelectMany(c => Words(c.ToString()))
            .Chunk(20_000).Select(words => string.Join(' ', words) + " o'neil's O'BRIEN'S x'").ToArray();
        await Parallel.ForEachAsync(types, async (type, _) =>
        {
            var token = Assert.Single((await LoadedAsync(new CatalogItemDetail { Type = type })).SourceTokens);
            var expected = CultureInfo.InvariantCulture.TextInfo.ToTitleCase(type);
            if (token == expected) return;
            var words = expected.Split(' ').Zip(token.Split(' ')).Where(pair => pair.First != pair.Second)
                .Select(pair => Regex.Replace($"{pair.First}|{pair.Second}", "[^ -~]", c => $"\\u{(int)c.Value[0]:x4}"));
            Assert.Fail(string.Join('\n', words.Take(40)));
        });
    }

    [Fact]
    public async Task TheFilesAreReadOnceAndSharedByEveryCopy()
    {
        var title = await LoadedAsync("""{"type":"movie","versions":[{"file_id":"1"}],"playback_variants":[{"variant_id":"v"}]}""");
        var copy = title with { Title = "Copy" };
        Assert.Same(title.Versions[0], copy.Versions[0]);
        Assert.Same(title.PlaybackVariants[0], copy.PlaybackVariants[0]);
        Assert.Empty((copy with { Versions = [] }).Versions);
        Assert.Equal("1", Assert.Single(copy.Versions).FileId);
    }

    /// <summary>The generated client gave up on the whole title; its page now shows it, and Play leaves the file to the server.</summary>
    [Fact]
    public async Task FilesThatCannotBeReadAreNone()
    {
        var title = await LoadedAsync("""{"type":"movie","title":"Shown","versions":[{"file_id":"1","bitrate":1.5}],"playback_variants":[{}]}""");
        Assert.Equal("Shown", title.Title);
        Assert.Empty(title.Versions);
        Assert.Empty(title.PlaybackVariants);
    }

    [Fact]
    public async Task AReadGoesOnWhenItsFirstCallerLeaves()
    {
        using var answered = new ManualResetEventSlim();
        using var server = new LoopbackApiServer(_ =>
        {
            answered.Wait();
            return (200, """{"title":"Shared"}""");
        });
        using var client = SignedIn(server);
        using var left = new CancellationTokenSource();
        var first = client.Detail.GetAsync("m").WaitAsync(left.Token);
        left.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => first);
        var second = client.Detail.GetAsync("m");
        answered.Set();
        Assert.Equal("Shared", (await second).Title);
        Assert.Single(server.Requests);
    }

    [Fact]
    public async Task AStoppedCallSendsNothing()
    {
        using var server = InOrder("{}");
        using var client = SignedIn(server);
        using var cancelled = new CancellationTokenSource();
        cancelled.Cancel();
        var (feed, token) = (client.Detail, cancelled.Token);
        foreach (var call in new Func<Task>[]
        {
            () => feed.LoadAsync("m", token), () => feed.SeasonsAsync("m", token), () => feed.EpisodesAsync("m", 1, token),
            () => feed.IsFavoriteAsync("m", token), () => feed.SetWatchlistAsync("m", true, token),
            () => feed.SaveTrackChoiceAsync(Movie("m"), File, PlaybackSelectorKind.Audio, null, token),
        })
        {
            await Assert.ThrowsAnyAsync<OperationCanceledException>(call);
        }
        Assert.Empty(server.Requests);
    }
}
