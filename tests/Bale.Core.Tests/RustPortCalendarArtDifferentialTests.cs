using System.Collections.Concurrent;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.Reference.CalendarArtwork;

namespace Bale.Core.Tests;

/// <summary>
/// The art of the Calendar's cards as Rust chooses it (native/bale-core/src/calendar_calls/art.rs, memory.rs) against the
/// C# classes, over a server on this machine: the same requests, pictures and memory.
/// </summary>
public class RustPortCalendarArtDifferentialTests
{
    private static readonly DateOnly October = new(2026, 10, 1);
    private const int Width = 640, LogoWidth = 300;
    /// <summary>A time at which no address has run out.</summary>
    private static readonly DateTimeOffset Always = DateTimeOffset.UnixEpoch;
    private static readonly ArtworkWidths Widths = new(Poster: 1, Backdrop: Width, Logo: LogoWidth, Still: 2);

    // An address without a time, one that has run out, and two that last.
    private static readonly string[] Urls =
    [
        "\"/art/a.jpg\"", "\"art/b c.jpg?sig=1\"", "\"https://art.example/c.jpg?exp=1\"", "\"https://art.example/d.jpg?EXP=99999999999\"",
        "\"https://art.example/e.jpg?X-Amz-Date=20200101T000000Z&X-Amz-Expires=60\"", "\"https://art.example/f.jpg?x-amz-date=29990101T000000Z&X-Amz-Expires=60\"",
        "\"\"", "null", "null", "null", "1",
    ];

    private static string Detail(Random rng) => SettingsTestSupport.OddObject(rng,
        ("type", ["\"episode\"", "\"episode\"", "\"episode\"", "\"episode\"", "\"series\"", "\"Episode\"", "null"]),
        ("poster_url", Urls), ("backdrop_url", Urls), ("series_backdrop_url", Urls), ("logo_url", Urls),
        ("poster_is_episode_still", ["true", "false", "null", "1"]), ("backdrop_is_episode_still", ["true", "false", "null", "\"true\""]),
        ("position_seconds", ["0", "12.5", "-1", "null"]),
        ("user_state", ["{\"played\":true}", "{\"played\":false}", "{}", "null", "[]"]),
        ("user_data", ["{\"played\":true}", "{\"played\":false}", "{\"played\":false,\"is_in_progress\":true}", "{\"is_in_progress\":false}",
            "{\"position_seconds\":0}", "{\"position_seconds\":3,\"played\":false}", "{\"played\":null}", "null", "null"]));

    private static (int Status, string Json) DetailAnswer(Random rng) => rng.Next(100) switch
    {
        < 6 => (404, "{\"title\":\"Not found\"}"),
        < 9 => (500, "oops"),
        < 11 => (403, "{\"title\":\"Forbidden\",\"detail\":\"No\"}"),
        < 13 => (200, ""),
        < 14 => (200, "null"),
        < 15 => (200, "{"),
        _ => (200, Detail(rng)),
    };

    /// <summary>A server with one month, whose first day has these releases, and details that stay the same however often they are asked for.</summary>
    private static LoopbackApiServer Server(int seed, params string[] releases)
    {
        var details = new ConcurrentDictionary<string, (int, string)>();
        return new(request => request.Path.EndsWith("/calendar", StringComparison.Ordinal)
            ? (200, CalendarAnswers.Answer([CalendarAnswers.Bucket(October, releases)]))
            : details.GetOrAdd(request.Target, target => DetailAnswer(new Random(seed + target.Sum(letter => letter)))));
    }

    /// <summary>What the page drew for this art, with every address as .NET writes it; the server's own without its port.</summary>
    private static string Drawn(CardArt? art, LoopbackApiServer server) => art switch
    {
        null => "none",
        { Kind: ArtKind.Logo } logo => $"logo {Address(logo.Url, server)} over {Address(logo.PosterUrl, server)}",
        { } other => $"{other.Kind.ToString().ToLowerInvariant()} {Address(other.Url, server)}",
    };

    private static string? Address(Uri? uri, LoopbackApiServer server) => uri?.AbsoluteUri.Replace(server.Uri.AbsoluteUri, "server/", StringComparison.Ordinal);

    /// <summary>The same of what Rust draws of the first day, by the releases' places.</summary>
    private static string[] Drawn(BaleCorePage month, LoopbackApiServer server)
    {
        var clock = CalendarTestSupport.English;
        using var cards = month.CalendarDay(0, clock);
        return JsonNode.Parse(cards.Span)!.AsArray().Select((card, index) =>
        {
            var release = month.CalendarRelease(0, index, clock)!;
            var art = card!["art"]!;
            string? Key(string name) => Address(art[name] is { } key ? new Uri((string)key!) : null, server);
            var (kind, text) = ((string)art["kind"]!, release.Art) switch
            {
                ("none", "none") => ("none", "none"),
                ("cover", "still" or "wide") => ("cover", $"{release.Art} {Key("key")}"),
                ("poster", "poster") => ("poster", $"poster {Key("key")}"),
                ("title", "logo") => ("title", $"logo {Key("logo")} over {Key("background")}"),
                var other => throw new InvalidOperationException($"{other}"),
            };
            Assert.Equal(kind == "title" && art["background"] is not null, release.ArtOverPoster);
            return text;
        }).ToArray();
    }

    /// <summary>Reads the art of the cards that want one, all at once, and puts it into the month.</summary>
    private static async Task<BaleCorePage> LoadAsync(BaleCoreApi api, BaleCorePage month, EpisodeImagePreference images, bool titleArt)
    {
        var wanted = month.CalendarWanted(0, DateTimeOffset.UtcNow);
        var read = await Task.WhenAll(wanted.Select(async card => (Id: card.GetProperty("id").GetString()!, Art: await ArtAsync(api, card, images, titleArt))));
        foreach (var (id, art) in read)
        {
            using var before = month;
            month = month.WithCalendarArt(0, id, art);
        }
        return month;
    }

    private static Task<JsonElement> ArtAsync(BaleCoreApi api, JsonElement card, EpisodeImagePreference images, bool titleArt) =>
        api.CallAsync("calendar.art", BaleCoreApiJson.Default.JsonElement, default, json =>
        {
            json.WritePropertyName("card");
            card.WriteTo(json);
            Widths.Write(json);
            CalendarTestSupport.WriteSettings(json, "settings", titleArt, images);
        });

    private static async Task<CardArt?[]> LoadOldAsync(CalendarArtwork artwork, IReadOnlyList<CalendarItem> items, EpisodeImagePreference images, bool titleArt)
    {
        var art = new CardArt?[items.Count];
        await artwork.LoadDayAsync(items, Width, Task.FromResult(images), () => true, (index, image) => art[index] = image, Task.FromResult(titleArt), LogoWidth);
        return art;
    }

    [Fact]
    public async Task RandomDaysShowTheSameArtForTheSameRequests()
    {
        int known = 0, wanted = 0;
        for (var seed = 0; seed < 400; seed++)
        {
            var rng = new Random(seed);
            var images = (EpisodeImagePreference)rng.Next(4);
            var titleArt = rng.Next(2) == 0;
            // Distinct ids: a day never has a title twice.
            var releases = Enumerable.Range(0, rng.Next(1, 14)).Select(index => SettingsTestSupport.OddObject(rng,
                    ("type", ["\"episode\"", "\"episode\"", "\"episode\"", "\"movie\"", "\"season_premiere\"", "\"special\""]),
                    ("series_id", ["\"s1\"", "\"s2\"", "\" s/3 \"", "\" \"", "null"]), ("watched", ["true", "false", "null"]),
                    ("poster_url", Urls), ("title", ["\"x\""]))
                .Insert(1, $"\"content_id\":\"id {index}\",").Replace(",}", "}", StringComparison.Ordinal)).ToArray();
            using var server = Server(seed, releases);
            using var oldServer = Server(seed, releases);
            using var client = CalendarTestSupport.Client(oldServer);
            using var api = SettingsTestSupport.Connect(server);
            var artwork = new CalendarArtwork(GeneratedClient.Of(client), client.Browse, TimeProvider.System);
            var items = (await new CalendarFeedReference(GeneratedClient.Of(client), client.Browse).LoadMonthAsync(October, CalendarFilter.All, TimeZoneInfo.Utc,
                CalendarTestSupport.EnglishCulture)).Days[0].Items;

            // The second visit finds what the first one kept, and reads again what failed or ran out.
            var asked = new (string[] Old, string[] New)[2];
            for (var visit = 0; visit < 2; visit++)
            {
                var (oldBefore, before) = (oldServer.Requests.Length, server.Requests.Length);
                var month = await CalendarTestSupport.ReadAsync(api, October, widths: Widths, images: images, titleArt: titleArt);
                var missing = month.CalendarWanted(0, Always).Select(card => card.GetProperty("id").GetString()).ToHashSet();
                var drawn = Drawn(month, server);
                for (var index = 0; index < items.Count; index++)
                {
                    var isKnown = artwork.TryGetCachedImage(items[index], Width, images, titleArt, LogoWidth, out var image);
                    Assert.Equal((isKnown, isKnown ? Drawn(image, oldServer) : "none"), (!missing.Contains(items[index].ContentId), drawn[index]));
                    _ = isKnown ? known++ : wanted++;
                }

                var expected = await LoadOldAsync(artwork, items, images, titleArt);
                month = await LoadAsync(api, month, images, titleArt);
                using (month) Assert.Equal(expected.Select(art => Drawn(art, oldServer)), Drawn(month, server));
                asked[visit] = (Asked(oldServer, oldBefore), Asked(server, before));
                Assert.Equal(asked[visit].Old.Distinct(), asked[visit].New.Distinct());
            }
            // What isn't kept is asked for again by every card that comes after its answer, so how often depends on the timing.
            Assert.All(asked[0].Old.Except(asked[1].Old), kept => Assert.Single(asked[0].New, kept));
        }
        Assert.True(known > 500 && wanted > 500, $"{known} known, {wanted} wanted");

        static string[] Asked(LoopbackApiServer server, int before) => server.Requests.Skip(before).Select(request => request.Target)
            .Where(target => target.Contains("/catalog/items/", StringComparison.Ordinal)).Order(StringComparer.Ordinal).ToArray();
    }

    [Fact]
    public async Task TheMemoryKeepsTheSame256Reads()
    {
        var releases = Enumerable.Range(0, 300).Select(index => $$"""{"content_id":"m{{index}}","type":"movie"}""").ToArray();
        using var server = Server(1, releases);
        using var client = CalendarTestSupport.Client(server);
        using var api = SettingsTestSupport.Connect(server);
        var artwork = new CalendarArtwork(GeneratedClient.Of(client), client.Browse, TimeProvider.System);
        var items = (await new CalendarFeedReference(GeneratedClient.Of(client), client.Browse).LoadMonthAsync(October, CalendarFilter.All, TimeZoneInfo.Utc,
            CalendarTestSupport.EnglishCulture)).Days[0].Items;
        using var month = await CalendarTestSupport.ReadAsync(api, October, widths: Widths);
        var cards = month.CalendarWanted(0, Always);
        Assert.Equal(300, cards.Length);
        foreach (var index in Enumerable.Range(0, 200).Concat(Enumerable.Range(0, 50)).Concat(Enumerable.Range(200, 100)))
        {
            await LoadOldAsync(artwork, [items[index]], EpisodeImagePreference.Show, true);
            await ArtAsync(api, cards[index], EpisodeImagePreference.Show, true);
        }
        using var again = await CalendarTestSupport.ReadAsync(api, October, widths: Widths);
        var missing = again.CalendarWanted(0, Always).Select(card => card.GetProperty("id").GetString());
        var expected = items.Where(item => !artwork.TryGetCachedImage(item, Width, EpisodeImagePreference.Show, true, LogoWidth, out _)).Select(item => item.ContentId);
        Assert.Equal(expected, missing);
        Assert.InRange(missing.Count(), 45, 200);
    }

    [Fact]
    public async Task AnotherProfileReadsItsOwnArt()
    {
        var profile = "a";
        using var server = new LoopbackApiServer(request => request.Path.EndsWith("/calendar", StringComparison.Ordinal)
            ? (200, CalendarAnswers.Answer([CalendarAnswers.Bucket(October, ["""{"content_id":"m","type":"movie"}"""])]))
            : (200, $$"""{"type":"movie","backdrop_url":"/{{request.Headers["X-Profile-Id"]}}.jpg"}"""));
        using var api = new BaleCoreApi(ServerAddress.ToBaseUrl(server.Uri), (_, _) =>
            Task.FromResult<IReadOnlyList<KeyValuePair<string, string>>>([new("X-Profile-Id", profile)]));
        foreach (var (next, known) in new[] { ("a", false), ("a", true), ("b", false), ("b", true), ("a", false) })
        {
            profile = next;
            var month = await CalendarTestSupport.ReadAsync(api, October, widths: Widths);
            Assert.Equal(known ? 0 : 1, month.CalendarWanted(0, Always).Length);
            month = await LoadAsync(api, month, EpisodeImagePreference.Show, true);
            using (month) Assert.Equal($"wide server/{next}.jpg", Assert.Single(Drawn(month, server)));
        }
    }

    [Fact]
    public async Task AStandInStaysUntilBetterArtComes()
    {
        var status = 500;
        using var server = new LoopbackApiServer(request => request.Path.EndsWith("/calendar", StringComparison.Ordinal)
            ? (200, CalendarAnswers.Answer([CalendarAnswers.Bucket(October, ["""{"content_id":"m","type":"movie","poster_url":"/poster.jpg"}"""])]))
            : (status, """{"type":"movie","backdrop_url":"/wide.jpg"}"""));
        using var api = SettingsTestSupport.Connect(server);
        var month = await LoadAsync(api, await CalendarTestSupport.ReadAsync(api, October, widths: Widths), EpisodeImagePreference.Show, true);
        Assert.Equal("poster server/silo/poster.jpg", Assert.Single(Drawn(month, server)));
        Assert.Single(month.CalendarWanted(0, Always));
        status = 200;
        month = await LoadAsync(api, month, EpisodeImagePreference.Show, true);
        using var _ = month;
        Assert.Equal("wide server/silo/wide.jpg", Assert.Single(Drawn(month, server)));
        Assert.Empty(month.CalendarWanted(0, Always));
    }

    [Fact]
    public async Task AnArtForACardThatIsGoneChangesNothing()
    {
        using var server = Server(1, """{"content_id":"m","type":"movie"}""");
        using var api = SettingsTestSupport.Connect(server);
        using var month = await CalendarTestSupport.ReadAsync(api, October, widths: Widths);
        var art = JsonSerializer.Deserialize<JsonElement>("""{"art":{"kind":"wide","address":"https://art.example/w.jpg","poster":null},"stand_in":false}""");
        foreach (var (day, id) in new[] { (0, "other"), (1, "m"), (99, "m") })
        {
            using var same = month.WithCalendarArt(day, id, art);
            Assert.Equal(["none"], Drawn(same, server));
        }
        using var changed = month.WithCalendarArt(0, "m", art);
        Assert.Equal(["wide https://art.example/w.jpg"], Drawn(changed, server));
        Assert.Equal(["none"], Drawn(month, server));
    }
}
