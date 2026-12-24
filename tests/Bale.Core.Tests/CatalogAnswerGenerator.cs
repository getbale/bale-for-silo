using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Bale.Core.Tests;

/// <summary>
/// Random answers of the sections and discover endpoints for <see cref="RustPortCatalogDifferentialTests"/>, as JSON text:
/// real-looking values, those that trip ports (blank, padded, mixed case, non-ASCII, title separators, extreme numbers) and
/// values of another JSON type. Never what makes the generated client throw: there Rust goes on by design.
/// </summary>
internal sealed partial class CatalogAnswerGenerator(Random rng)
{
    private static readonly string[] Texts =
    [
        "", " ", "\t\u00a0", " padded ", "Dune", "dune: part two", "A: ", ": b", "Tom — Jerry", "x – y – z", "One - Two: Three",
        " - ", "Amélie", "İstanbul ſtraße ı", "ΣΊΣΥΦΟΣ ς", "日本 - 語", "😀: 𐐨 ok", "\"quoted\" <b>&amp;</b>", "line\nbreak", "e\u0301: fin",
    ];

    private static readonly string[] Types =
        ["movie", "series", "episode", "episode", "season", "audiobook", "Episode", " EPISODE ", "Ebook", " manga", "", "  ", "tv show"];

    private static readonly string[] SectionTypes =
    [
        "recently_added", "continue_watching", "Continue_Watching ", "in_progress", "next_up", "home_UP_NEXT", "genre", "",
        "collection_posters", "collection_posters", "Collection_Posters", "for_you",
    ];

    private static readonly string[] Hosts = ["", "", "", "https://art.example", "HTTPS://Art.Example:443", "http://art.example:80", "https://cdn.example:8443",
        "https://user:pw@art.example", "https://api.dicebear.com", "https://bücher.example"];

    private static readonly string[] PathParts =
        ["art", "Art", "poster.jpg", "still 1.webp", "a%20b", "%41%7e%2F%2f", "%e6%97%a5", "日本", "..", ".", "x%zz", "(1)'!*", "a+b,c;d=e@f", "%FF%25", "[x]{y}|z", ""];

    private static readonly string[] Queries = ["", "", "?sig=1", "?sig=2", "?seed=a b&x=%41", "?u=https://x/y", "#frag", "?q=日#f"];

    private static readonly long[] Integers = [0, 1, -1, 2, 5, 7, 19, 20, 21, 59, 60, 61, 120, 1999, 2024, 10_000, -300, int.MaxValue, long.MaxValue, long.MinValue];

    private static readonly double[] Doubles =
        [0, -0.0, 0.04, 0.05, 0.25, 1, 6.25, 6.35, 7.65, 9.949999, 9.95, 10, 10.0001, -3, 29, 30, 90, 150, 3570, 3600, 5400.5, 1e9, 1e300, 5e-324];

    public T Pick<T>(params T[] values) => values[rng.Next(values.Length)];

    private bool Chance(int percent) => rng.Next(100) < percent;

    public string Text() => Pick(Texts);

    public string Url()
    {
        var url = new StringBuilder(Pick(Hosts));
        for (var parts = rng.Next(1, 5); parts > 0; parts--) url.Append('/').Append(Pick(PathParts));
        url.Append(Pick(Queries));
        // Never around a relative one: C# then loses the server's path, or throws.
        if (Chance(3) && url[0] != '/') return " " + url + " ";
        if (Chance(3)) return "";
        return url.Length > 1 && url[0] == '/' && Chance(30) ? url.ToString(1, url.Length - 1) : url.ToString();
    }

    /// <summary>Sets a field: mostly the value, sometimes missing, null or of a type the field isn't.</summary>
    private void Set(JsonObject target, string name, int present, Func<JsonNode?> value)
    {
        if (!Chance(present)) return;
        target[name] = rng.Next(60) switch
        {
            0 => null,
            1 => true,
            2 => new JsonObject { ["x"] = 1 },
            _ => value(),
        };
    }

    private void SetFlag(JsonObject target, string name, int present) =>
        target.Add(name, Chance(present) ? JsonValue.Create(Chance(50)) : Pick<JsonNode?>(null, JsonValue.Create("true"), JsonValue.Create(1)));

    private JsonArray TextArray(params string[] values)
    {
        var array = new JsonArray();
        for (var count = rng.Next(0, 5); count > 0; count--) array.Add(Pick(values));
        return array;
    }

    public JsonObject Item(int index)
    {
        var item = new JsonObject { ["unknown_field"] = new JsonObject { ["deep"] = new JsonArray(1, "x", null) } };
        Set(item, "content_id", 96, () => Pick("c" + index, "c" + rng.Next(6), "s1", "", "日本"));
        Set(item, "type", 95, () => Pick(Types));
        Set(item, "title", 92, () => Text());
        Set(item, "overview", 70, () => Text());
        Set(item, "series_title", 60, () => Text());
        Set(item, "series_id", 60, () => Pick("s1", "s2", "s" + index, "", " "));
        Set(item, "play_content_id", 30, () => Pick("p1", ""));
        Set(item, "year", 70, () => Pick(Integers));
        Set(item, "runtime", 60, () => Pick(Integers));
        Set(item, "duration_seconds", 60, () => Pick(Doubles));
        Set(item, "position_seconds", 60, () => Pick(Doubles));
        Set(item, "progress_updated_at", 40, () => Pick("2026-12-01T10:00:00Z", "2026-12-01T11:00:00+01:00", "2026-12-01T10:00:00.1234567Z",
            "2026-12-01T10:00:00.123456789Z", "2026-02-30T10:00:00Z", "soon", ""));
        Set(item, "item_source", 15, () => Pick("in_progress", "next_up", ""));
        foreach (var name in new[] { "poster_url", "backdrop_url", "logo_url", "series_poster_url", "series_backdrop_url" }) Set(item, name, 60, () => Url());
        // The same picture in two fields, once signed differently.
        if (Chance(20)) item["series_backdrop_url"] = item["backdrop_url"]?.DeepClone();
        if (Chance(50)) SetFlag(item, "poster_is_episode_still", 80);
        if (Chance(50)) SetFlag(item, "backdrop_is_episode_still", 80);
        Set(item, "content_rating", 60, () => Pick("PG-13", " tv-ma ", "", " ", "ſé"));
        Set(item, "advisory_age", 40, () => Pick(Integers));
        Set(item, "release_date", 50, () => Pick("2024-02-29", "1999-12-31", "0001-01-01", "2023-02-29", "", "x"));
        Set(item, "genres", 70, () => TextArray("Drama", "Sci-Fi & Fantasy", " ", "", "Crime"));
        if (Chance(5)) item["genres"] = new JsonArray(null, 5, "Drama", new JsonObject());
        Set(item, "rating_imdb", 60, () => Pick(Doubles));
        Set(item, "rating_tmdb", 60, () => Pick(Doubles));
        Set(item, "rating_rt_critic", 40, () => Pick(Integers));
        Set(item, "rating_rt_audience", 40, () => Pick(Integers));
        Set(item, "original_language", 60, () => Pick("en", "ja", "pt-BR", "zh-Hant-TW", "fil", "zz-invalid-code", "", " ", "EN"));
        Set(item, "studios", 40, () => TextArray(" ", "", " Studio ", "A24"));
        Set(item, "networks", 40, () => TextArray(" ", "", "HBO "));
        Set(item, "show_status", 40, () => Pick("Returning Series", "ENDED", "canceled", "Pilot", "", " "));
        Set(item, "availability", 40, () => new JsonObject { ["have"] = Pick(Integers), ["total"] = Pick(Integers) });
        Set(item, "overlay_summary", 80, Overlay);
        Set(item, "user_state", 70, UserState);
        return item;
    }

    private JsonObject Overlay()
    {
        var overlay = new JsonObject();
        Set(overlay, "resolution", 80, () => Pick("2160p", " 4K ", "uhd", "1080p", "720p", "480p", "4320P", "8k", "", " ", "576i"));
        Set(overlay, "hdr", 60, () => Pick("DV", "DV HDR10", "HDR10+", "HLG", "", " "));
        Set(overlay, "audio", 60, () => Pick("Atmos", "EAC3", "", " "));
        Set(overlay, "audio_channels", 60, () => Pick("5.1", "7.1(side)", "Stereo", "atmos", "", " ", " 2.0 "));
        Set(overlay, "video_codec", 60, () => Pick("HEVC", "", "AV1"));
        Set(overlay, "container", 40, () => Pick("mkv", ""));
        Set(overlay, "aspect_ratio", 40, () => Pick("2.39:1", ""));
        Set(overlay, "release_type", 60, () => Pick("BluRay", "WEB-DL", ""));
        Set(overlay, "edition", 40, () => Text());
        if (Chance(60)) SetFlag(overlay, "multi_audio", 80);
        if (Chance(60)) SetFlag(overlay, "multi_sub", 80);
        return overlay;
    }

    private JsonObject UserState()
    {
        var state = new JsonObject();
        if (Chance(70)) SetFlag(state, "played", 80);
        if (Chance(60)) SetFlag(state, "in_watchlist", 80);
        if (Chance(60)) SetFlag(state, "is_favorite", 80);
        Set(state, "watched_count", 60, () => Pick(Integers));
        Set(state, "unplayed_count", 60, () => Pick(Integers));
        return state;
    }

    private JsonArray Items()
    {
        var items = new JsonArray();
        var count = Chance(8) ? rng.Next(19, 24) : rng.Next(0, 6);
        for (var i = 0; i < count; i++) items.Add(Item(i));
        return items;
    }

    private JsonObject Collection()
    {
        var collection = new JsonObject();
        Set(collection, "id", 95, () => Pick("1", "2", "3", "", " ", "é"));
        // Not through Set: the generated client throws on a source that is no string.
        if (Chance(95)) collection["source"] = Pick("library", "library", "user", "USER", " Library ", "other", "");
        Set(collection, "library_id", 85, () => Pick("1", "2", "007", "0", "-1", "+1", " 1", "x", "", "9223372036854775807", "9223372036854775808"));
        Set(collection, "creator_profile_id", 50, () => Pick("me", "other", "", " "));
        Set(collection, "title", 90, () => Text());
        Set(collection, "poster_url", 70, () => Url());
        Set(collection, "backdrop_url", 50, () => Url());
        Set(collection, "item_count", 60, () => Pick(Integers));
        return collection;
    }

    private JsonObject Section(int index)
    {
        var section = new JsonObject();
        Set(section, "id", 92, () => Pick("r" + index, "r" + index, "r0", "", " "));
        Set(section, "title", 92, () => Text());
        Set(section, "section_type", 95, () => Pick(SectionTypes));
        if (Chance(40)) SetFlag(section, "featured", 50);
        Set(section, "item_limit", 50, () => Pick(Integers));
        Set(section, "total_count", 60, () => Pick(Integers));
        Set(section, "items", 95, () => Items());
        Set(section, "collections", 60, () =>
        {
            var collections = new JsonArray();
            for (var count = rng.Next(0, 6); count > 0; count--) collections.Add(Collection());
            return collections;
        });
        return section;
    }

    public string Sections()
    {
        var sections = new JsonArray();
        for (int i = 0, count = rng.Next(0, 6); i < count; i++) sections.Add(Section(i));
        return Written(new JsonObject { ["sections"] = sections });
    }

    public string Discover()
    {
        var rows = new JsonArray();
        for (int i = 0, count = rng.Next(0, 5); i < count; i++)
        {
            var row = new JsonObject();
            Set(row, "key", 92, () => "k" + i);
            Set(row, "title", 92, () => Text());
            Set(row, "kind", 90, () => Pick(SectionTypes));
            Set(row, "items", 95, () => Items());
            rows.Add(row);
        }
        return Written(new JsonObject { ["items"] = rows });
    }

    /// <summary>A library's Collections list, with groups or, from an older server, without.</summary>
    public string CollectionShelves()
    {
        var answer = new JsonObject();
        if (Chance(80)) Set(answer, "groups", 90, () => new JsonArray(Enumerable.Range(0, rng.Next(0, 5)).Select(_ => (JsonNode)Shelf()).ToArray()));
        // Not through Set: the generated client makes an empty shelf of a value that is no object, which hides the flat list.
        if (Chance(60)) answer["ungrouped"] = Chance(90) ? Shelf() : null;
        if (Chance(60)) answer["collections"] = Shelf()["collections"]?.DeepClone();
        return Written(answer);

        JsonObject Shelf()
        {
            var shelf = new JsonObject();
            Set(shelf, "name", 90, () => Text());
            Set(shelf, "kind", 60, () => Pick("user_collections", "user_collections", "User_Collections", "genre", ""));
            Set(shelf, "sort_order", 80, () => Pick(0, 1, 2, -1));
            Set(shelf, "collections", 95, () => new JsonArray(Enumerable.Range(0, rng.Next(0, 4)).Select(_ =>
            {
                var collection = new JsonObject();
                Set(collection, "id", 95, () => Pick("1", "2", "3", "", "é"));
                Set(collection, "title", 90, () => Text());
                Set(collection, "poster_url", 70, () => Url());
                return (JsonNode)collection;
            }).ToArray()));
            return shelf;
        }
    }

    /// <summary>
    /// The pages of a grid, page n behind the cursor "pn": some empty, some with hidden titles only, some totals missing.
    /// </summary>
    public string[] GridPages(int count)
    {
        var pages = new string[count];
        for (var i = 0; i < count; i++)
        {
            var items = new JsonArray();
            // An empty page would end every grid but History's.
            for (int item = 0, size = i == count - 1 ? rng.Next(0, 5) : rng.Next(1, 7); item < size; item++)
            {
                var card = Item(i * 10 + item);
                if (Chance(25)) card["type"] = Pick("ebook", " Comics", "audiobook", "series", "movie");
                items.Add(card);
            }
            var answer = new JsonObject
            {
                ["items"] = items,
                ["page"] = i == count - 1 ? new JsonObject { ["has_more"] = false }
                    : new JsonObject { ["has_more"] = true, ["next_cursor"] = "p" + (i + 1) },
            };
            Set(answer, "total", 70, () => Pick(Integers));
            if (Chance(70)) SetFlag(answer, "total_exact", 80);
            pages[i] = Written(answer);
        }
        return pages;
    }

    private static readonly string[] BadgeIds =
    [
        "resolution", "hdr", "resolution_hdr", "resolution_hdr_audio", "audio", "audio_channels", "video_codec", "container", "aspect_ratio",
        "release_type", "edition", "multi_audio", "multi_sub", "rating_imdb", "rating_tmdb", "rating_rt", "rating_rt_audience", "content_rating",
        "advisory_age", "year", "runtime", "original_language", "studio", "network", "show_status", "request_status", "availability",
    ];

    /// <summary>A profile's card-overlays document; <paramref name="image"/> is an image the server has.</summary>
    public string Overlays(string image, string? preset = null)
    {
        var items = new JsonObject();
        foreach (var id in BadgeIds)
        {
            if (Chance(20)) continue;
            var item = new JsonObject { ["enabled"] = Chance(60) };
            if (Chance(60)) item["position"] = Pick("top-left", "bottom-left", "bottom-right", "left-edge", "right-edge");
            if (Chance(40)) item["accentColor"] = Color(6);
            if (Chance(25)) item["image"] = image;
            items[id] = item;
        }
        var document = new JsonObject
        {
            ["version"] = 2,
            ["preset"] = preset ?? Pick("minimal", "classic", "vibrant", "pill", "square", "plate", "band"),
            ["items"] = items,
            ["order"] = new JsonArray(Pick(BadgeIds), Pick(BadgeIds), Pick(BadgeIds)),
        };
        if (Chance(60))
        {
            var style = new JsonObject();
            if (Chance(50)) style["size"] = Pick(0.75, 1, 1.3, 2);
            if (Chance(50)) style["shape"] = Pick("pill", "rounded", "square");
            if (Chance(50)) style["background"] = Color(8);
            if (Chance(30)) style["textColor"] = Color(6);
            if (Chance(30)) style["borderColor"] = Color(8);
            if (Chance(50)) style["borderWidth"] = Pick(0, 1, 3);
            if (Chance(50)) style["fontWeight"] = Pick("regular", "semibold", "extrabold");
            if (Chance(50)) style["uppercase"] = Chance(50);
            document["style"] = style;
        }
        return Written(document);
    }

    private string Color(int digits) => "#" + string.Concat(Enumerable.Range(0, digits).Select(_ => "0123456789abcdefABCDEF"[rng.Next(22)]));

    private static string Written(JsonObject answer) => answer.ToJsonString(JsonSerializerOptions.Default);
}
