using System.Text.Json.Nodes;

namespace Bale.Core.Tests;

// What Requests reads, for RequestsFeedDifferentialTests.
internal sealed partial class CatalogAnswerGenerator
{
    /// <summary>Of a request or a title, whichever of its fields has it.</summary>
    internal static readonly string?[] RequestStates =
    [
        null, "", " ", "pending", "approved", "processing", "partially_available", "available", "declined", "failed", "cancelled",
        "completed", "downloading", "queued", "active", "future", "Pending", " pending", "İ",
    ];

    internal static readonly string?[] RequestReasons =
    [
        null, "", " \u00a0", "already_requested", " already_available ", "quota_exceeded", "limit_reached", "requests_disabled",
        "blocked", "requesting_blocked", "validation_failed", "invalid_state", "not_found", "request_unconfirmed", "new_token_2",
        "new_token\n", "new\ntoken", "disk full", "ı x", "istanbul is full", "ß sharp", "éa", "e\u0301a", "😀 x", "ǆ x", "٣", "\u0085x y\u2003",
        "already_Requested", "a-b", "\u200bx", "\0x",
    ];

    private static readonly string[] RequestTypes =
        ["", "audiobook", "audiobooks", "ebook", " MOVIE ", "Series", "SERİES", "\u2003series\n", "person", "movıe"];

    private static readonly string[] Images =
    [
        "/p.jpg", "/p.jpg", "/p.jpg?sig=1", "/日本 1.jpg", "/a%41/../b.jpg", "//host/x.jpg", "https://art.example/a.jpg?sig=2",
        "HTTP://Art.Example:80/A.jpg", "https://bücher.example/x", "https://", "ftp://art.example/x.jpg", "file:///x.jpg", "x.jpg", "", " ",
    ];

    /// <summary>Few distinct instants, some of them in another offset, so equal times are common.</summary>
    private static readonly string[] Times =
    [
        "2026-11-02T12:00:00Z", "2026-11-02T13:00:00+01:00", "2026-11-02T12:00:00.0000001Z", "2026-11-02T12:00:00.123456789Z",
        "2026-12-20T23:30:00-05:00", "2026-07-01T00:00:00Z", "2026-02-30T10:00:00Z", "soon", "",
    ];

    private static readonly string[] Qualities = ["4K", "1080p", "720p", "", " ", "8K é"];

    /// <summary>A title as a shelf or "More like this" has it. Another number is another title; 0 has none.</summary>
    public JsonObject RequestResult(int number)
    {
        var title = new JsonObject
        {
            ["unknown_field"] = new JsonArray(1, "x", null),
            ["media_type"] = Chance(80) ? Pick("movie", "series") : Pick(RequestTypes),
        };
        if (number > 0) title["tmdb_id"] = number;
        AddFacts(title);
        Set(title, "title", 92, () => Text());
        Set(title, "availability", 70, () => Chance(50) ? "available" : Pick(RequestStates));
        Set(title, "library_content_id", 60, () => Pick("lib" + number, "", " ", "日本"));
        if (Chance(85)) title["request"] = Chance(5) ? null : Standing("r1");
        return title;
    }

    /// <summary>GET /requests/detail/{type}/{id}, of the title asked for.</summary>
    /// <param name="requests">The ids of requests for it.</param>
    public JsonObject RequestDetail(string type, long id, JsonObject[] titles, params string[] requests)
    {
        var detail = new JsonObject
        {
            ["media_type"] = type,
            ["tmdb_id"] = id,
            ["title"] = Pick("Harbor", "harbor: part two", "Été — the tale", "x – y – z", " padded ", "😀: 𐐨 ok"),
            ["request"] = Standing([.. requests, "someone-else"]),
        };
        AddFacts(detail);
        Set(detail, "availability", 60, () => Chance(40) ? "available" : Pick(RequestStates));
        Set(detail, "library_content_id", 60, () => Pick("lib" + id, "", " "));
        Set(detail, "content_rating", 60, () => Pick("PG-13", " tv-ma ", "", " ", "ſé"));
        foreach (var name in new[] { "runtime", "number_of_seasons", "tvdb_id" }) Set(detail, name, 70, () => Pick(Integers));
        Set(detail, "imdb_id", 60, () => Pick("tt0000001", ""));
        Set(detail, "director", 50, () => Pick(People));
        if (Chance(80)) detail["genres"] = TextArray("Drama", "Sci-Fi & Fantasy", " ", "", "Crime");
        if (Chance(60)) detail["creators"] = TextArray(People);
        if (Chance(90)) detail["recommendations"] = Results(titles);
        return detail;
    }

    /// <summary>A request as GET /requests/mine lists it.</summary>
    public JsonObject OwnRequest(string id, string type, long tmdbId)
    {
        var request = new JsonObject
        {
            ["id"] = id,
            ["media_type"] = type,
            ["tmdb_id"] = tmdbId,
            ["status"] = Pick(RequestStates) ?? "pending",
            ["outcome"] = Chance(60) ? "active" : Pick(RequestStates) ?? "failed",
        };
        AddFacts(request);
        Set(request, "title", 92, () => Text());
        Set(request, "state", 80, () => Chance(40) ? "pending" : Pick(RequestStates));
        Set(request, "outcome_reason", 60, () => Pick(RequestReasons));
        Set(request, "last_error", 60, () => Pick(RequestReasons));
        Set(request, "library_content_id", 60, () => Pick("lib" + tmdbId, "", " "));
        Set(request, "created_at", 85, () => Pick(Times));
        Set(request, "updated_at", 85, () => Pick(Times));
        if (Chance(70)) request["targets"] = Entries(3, () =>
        {
            var target = new JsonObject();
            Set(target, "quality", 80, () => Pick(Qualities));
            Set(target, "status", 80, () => Pick(RequestStates));
            return target;
        });
        return request;
    }

    private static readonly string[] ShelfKeys = ["trending_movies", "trending_series", "popular_movies", "popular_series", "İ", "new"];

    /// <summary>Shelves of these titles, with keys, places in the order and titles that come more than once.</summary>
    public JsonObject RepeatingDiscovery(JsonObject[] titles) => new()
    {
        ["items"] = Entries(8, () => new JsonObject
        {
            ["key"] = Pick(ShelfKeys), ["title"] = Text(), ["results"] = Entries(9, () => (JsonObject)Pick(titles).DeepClone()),
        }),
        ["row_order"] = Chance(40) ? null : Entries(8, () => new JsonObject { ["key"] = Pick(ShelfKeys), ["type"] = Pick("tmdb_chart", "genres") }),
    };

    /// <summary>GET /requests/discover: shelves of these titles, each key once, sometimes in an order of the admin's.</summary>
    public JsonObject Discovery(JsonObject[] titles)
    {
        string[] keys = ShelfKeys;
        var discovery = new JsonObject
        {
            ["items"] = new JsonArray(Some(keys).Select(key => (JsonNode)new JsonObject
            {
                ["key"] = key, ["title"] = Chance(90) ? Text() : null, ["results"] = Results(titles),
            }).ToArray()),
        };
        if (Chance(50))
        {
            discovery["row_order"] = new JsonArray(Some([.. keys, "gone"]).Select(key => (JsonNode)new JsonObject
            {
                ["key"] = key, ["type"] = Pick(null, "tmdb_chart", "tmdb_list", "studios", "networks", "genres", "Genres"),
            }).ToArray());
        }
        return discovery;
    }

    /// <summary>`RequestMediaState`: how a title stands with the server.</summary>
    public JsonObject Standing(params string[] requests)
    {
        var state = new JsonObject();
        Set(state, "state", 60, () => Pick(RequestStates));
        Set(state, "status", 50, () => Pick(RequestStates));
        Set(state, "reason", 70, () => Chance(60) ? "already_requested" : Pick(RequestReasons));
        Set(state, "request_id", 50, () => Pick(requests));
        foreach (var name in new[] { "requestable", "requested_by_viewer", "following" }) Set(state, name, 70, () => Chance(50));
        return state;
    }

    private void AddFacts(JsonObject title)
    {
        Set(title, "year", 80, () => Pick(Integers));
        Set(title, "overview", 80, () => Text());
        Set(title, "poster_path", 80, () => Pick(Images));
        Set(title, "backdrop_path", 80, () => Pick(Images));
        Set(title, "vote_average", 80, () => Pick(Doubles));
    }

    private JsonArray Results(JsonObject[] titles) => new(Some(titles).Select(title => title.DeepClone()).ToArray());

    /// <summary>A few of them, each once, in any order.</summary>
    private T[] Some<T>(T[] all)
    {
        var some = all.ToArray();
        rng.Shuffle(some);
        return some[..rng.Next(all.Length + 1)];
    }
}
