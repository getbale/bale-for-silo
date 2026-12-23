using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using Microsoft.Kiota.Abstractions;
using static Bale.Core.Tests.GridFeedTests;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

// The viewer's flags and track choices.
public sealed partial class TitleFeedTests
{
    private static readonly string[] Ids = ["m", "a b/c?d=é&%41", "series:show"];

    /// <summary>Tracks whose texts JSON has to escape.</summary>
    private static readonly FileVersion File = new()
    {
        FileId = "f",
        AudioTracks = [new() { Language = "eng", Codec = "eac3", Layout = "5.1", Title = "\"Main\" <b>\\ \U0001F600 é\n" }, new() { Language = "jpn", Channels = 2 }],
        SubtitleTracks = [new() { Index = 0, Language = "fre", Codec = "srt", Title = "SDH", External = true }, new() { Index = 10, Language = "eng", Forced = true }],
    };

    private static ItemDetail Movie(string id) => new(id, "movie", "", null, null, null, null, null, [], null, [], [], null, [], null, id, null, null,
        new ItemFlags(false, false, false), []);

    /// <summary>Every write of a title, through the generated client and through Rust: the same request, and the same failure.</summary>
    private static async Task SameWritesAsync(Func<LoopbackApiRequest, (int, string)> answer)
    {
        using var server = new LoopbackApiServer(request => answer(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        async Task SameAsync(Func<SiloApiClient, Task> today, Func<DetailFeed, Task> now)
        {
            var before = server.Requests.Length;
            await SameCallAsync(server, old, client, c => Done(today(c.Api)), c => Done(now(c.Detail)));
            // .NET escapes more characters of a body, so only that there is one can be compared.
            var sent = server.Requests[before..].Select(request => (request.Headers.GetValueOrDefault("Content-Type"),
                request.Body.Length > 0 ? "some" : request.Headers.GetValueOrDefault("Content-Length"))).ToArray();
            Assert.Equal(sent[..(sent.Length / 2)], sent[(sent.Length / 2)..]);
        }

        foreach (var id in Ids)
        {
            foreach (var on in new[] { true, false })
            {
                await SameAsync(api => TitleWritesReference.SetWatchlistAsync(api, id, on), feed => feed.SetWatchlistAsync(id, on));
                await SameAsync(api => TitleWritesReference.SetFavoriteAsync(api, id, on), feed => feed.SetFavoriteAsync(id, on));
                await SameAsync(api => TitleWritesReference.SetPlayedAsync(api, id, on), feed => feed.SetPlayedAsync(id, on));
            }
            foreach (int? track in new int?[] { 0, 1, null })
            {
                var audio = track is { } ordinal ? PlaybackTrackChoices.Audio(File, ordinal) : null;
                var subtitle = track is { } index ? PlaybackTrackChoices.Subtitle(File, index) : null;
                await SameAsync(api => TitleWritesReference.ChooseAudioAsync(api, id, audio),
                    feed => feed.SaveTrackChoiceAsync(Movie(id), File, PlaybackSelectorKind.Audio, track));
                await SameAsync(api => TitleWritesReference.ChooseSubtitlesAsync(api, id, subtitle),
                    feed => feed.SaveTrackChoiceAsync(Movie(id), File, PlaybackSelectorKind.Subtitles, track));
            }
            await SameAsync(api => TitleWritesReference.ChooseSubtitlesAsync(api, id, PlaybackTrackChoices.SubtitleOff()),
                feed => feed.SaveTrackPreferenceAsync(new PlayerTrackPreferenceWrite(id, Subtitle: PlaybackTrackChoices.SubtitleOff())));
        }

        static async Task<bool> Done(Task write)
        {
            await write;
            return true;
        }
    }

    [Theory]
    [InlineData(204, "")]
    [InlineData(200, "{}")]
    [InlineData(404, """{"title":"Not found","detail":"No such title"}""")]
    [InlineData(403, """{"title":"Forbidden"}""")]
    [InlineData(500, """{"title":"Down"}""")]
    public async Task EveryWriteIsTheSame(int status, string json) => await SameWritesAsync(_ => (status, json));

    [Fact]
    public async Task AWriteWithARejectedLoginIsSentAgainWithANewOne()
    {
        var rejected = 0;
        await SameWritesAsync(request =>
        {
            if (request.Path == "/api/v2/auth/refresh") return (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""");
            if (request.Bearer == "new") return (204, "");
            Interlocked.Increment(ref rejected);
            return (401, """{"title":"Unauthorized"}""");
        });
        // The first write of each client.
        Assert.Equal(2, rejected);
    }

    [Fact]
    public async Task AFavoriteIsReadTheSame()
    {
        foreach (var (status, json, expected) in new (int, string, bool?)[] { (200, """{"item_id":"e"}""", true), (200, "{}", true), (200, "null", true),
            (200, "", false), (204, "", false), (404, """{"title":"Not found"}""", false), (404, "", false), (403, """{"title":"No"}""", null), (500, """{"title":"Down"}""", null) })
        {
            foreach (var id in Ids)
            {
                var favorite = await SameCallAsync(_ => (status, json), client => MaybeAsync(TitleWritesReference.IsFavoriteAsync(client.Api, id)),
                    client => MaybeAsync(client.Detail.IsFavoriteAsync(id)));
                Assert.Equal(expected, favorite);
            }
        }
        using var proxy = InOrder("<html>");
        using var behind = SignedIn(proxy);
        await Assert.ThrowsAnyAsync<System.Text.Json.JsonException>(() => behind.Detail.IsFavoriteAsync("e"));

        static async Task<bool?> MaybeAsync(Task<bool> read) => await read;
    }

    [Fact]
    public async Task TrackChoicesGoOneAfterTheOtherAlsoAfterARefusal()
    {
        var arrived = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var release = new ManualResetEventSlim();
        using var server = new LoopbackApiServer(request =>
        {
            if (request.Method == "GET") return (200, "{}");
            if (request.Method == "DELETE") return (204, "");
            arrived.TrySetResult();
            release.Wait();
            return (500, """{"title":"Down"}""");
        });
        using var client = SignedIn(server);
        var feed = client.Detail;
        await feed.GetAsync("episode");
        var refused = feed.SaveTrackChoiceAsync(Movie("m"), File, PlaybackSelectorKind.Audio, 1);
        await arrived.Task.WaitAsync(TimeSpan.FromSeconds(5));
        var next = feed.SaveTrackChoiceAsync(Movie("m"), File, PlaybackSelectorKind.Audio, null);
        await Task.Delay(100);
        Assert.Equal(["GET", "PUT"], server.Requests.Select(request => request.Method));

        release.Set();
        Assert.Equal(500, (await Assert.ThrowsAnyAsync<ApiException>(() => refused)).ResponseStatusCode);
        await next.WaitAsync(TimeSpan.FromSeconds(5));
        // Another title's detail can hold the choice too.
        await feed.GetAsync("episode");
        Assert.Equal(["GET", "PUT", "DELETE", "GET"], server.Requests.Select(request => request.Method));
    }
}
