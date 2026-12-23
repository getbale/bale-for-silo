using System.Globalization;

namespace Bale.Core.Tests;

/// <summary>Random answers of GET /calendar as JSON text: usual values, and those that trip ports.</summary>
internal static class CalendarAnswers
{
    // Ordinal, cultural and code point order all differ on these.
    private static readonly string[] Titles =
        ["\"b\"", "\"B\"", "\"a\"", "\"a\"", "\"á\"", "\"Á\"", "\"z\"", "\"Z\"", "\"ß\"", "\"日本\"", "\"😀\"", "\"\\uffee\"", "\" a\"", "\"\"", "null", "1"];

    private static readonly string[] Types =
    [
        "\"episode\"", "\"episode\"", "\"episode\"", "\"episode\"", "\" Episode \"", "\"movie\"", "\"movie\"", "\"MOVIE\"",
        "\"season_premiere\"", "\"Season_Premiere\"", "\"special\"", "\"\"", "null", "1",
    ];

    private static readonly string[] Numbers = ["0", "1", "2", "12", "123", "-1", "9223372036854775807", "null", "\"1\""];

    private static readonly string[] Badges =
        ["[]", "[]", "[\"digital\"]", "[\"physical\"]", "[\"physical\",\"digital\"]", "[\"Digital\"]", "[\"finale\",null,1,\"physical\"]", "null", "\"digital\"", "{}"];

    private static readonly string[] WallClocks =
        ["\"20:00\"", "\"21:30\"", "\"00:00\"", "\"00:00\"", "\"0:00\"", "\"8:30 PM\"", "\" 9:05\"", "\"23:59:59.5\"", "\"24:00\"", "\"late\"", "\" \"", "\"\"", "null", "2000"];

    private static readonly string[] Posters =
        ["\"/art/p1.jpg?sig=1\"", "\"https://art.example/p2.jpg?exp=1\"", "\"art/p 3.jpg\"", "\"\"", "null", "1"];

    /// <summary>What may be in the place of a list: null makes the answer incomplete, all else is an empty list.</summary>
    private static readonly string[] NoLists = ["null", "{}", "\"\"", "0", "false", "[]"];

    /// <summary>A month from <paramref name="first"/> on.</summary>
    /// <returns>
    /// Readable: the same without an <c>air_at</c> that is no time, at which the generated client gives up. Rust takes
    /// such a field for a missing one, so that it doesn't cost the month.
    /// </returns>
    public static (string Json, string Readable) Month(Random rng, DateOnly first, int days)
    {
        List<(string Json, string Readable)> buckets = [];
        for (var day = -2; day < days + 2; day++)
        {
            if (rng.Next(100) >= 60) continue;
            var date = first.AddDays(day);
            // Now and then a second bucket of the same day.
            for (var count = rng.Next(100) < 6 ? 2 : 1; count > 0; count--) buckets.Add(Bucket(rng, date));
        }
        // An answer that isn't complete.
        if (rng.Next(100) < 6) buckets.Add(rng.Next(6) switch
        {
            0 => ("null", "null"),
            1 => ("{\"date\":\"soon\",\"items\":[]}", "{\"date\":\"soon\",\"items\":[]}"),
            2 => ("{\"date\":\"2026-01-01\"}", "{\"date\":\"2026-01-01\"}"),
            3 => ("{\"date\":\"2026-01-01\",\"items\":[null]}", "{\"date\":\"2026-01-01\",\"items\":[null]}"),
            4 => NoItems(NoLists[rng.Next(NoLists.Length)]),
            _ => ("{\"date\":\"2026-01-01\",\"items\":[{\"content_id\":\"\\u00a0\"}]}", "{\"date\":\"2026-01-01\",\"items\":[{\"content_id\":\"\\u00a0\"}]}"),
        });
        var order = buckets.OrderBy(_ => rng.Next()).ToArray();
        return (Answer(order.Select(bucket => bucket.Json)), Answer(order.Select(bucket => bucket.Readable)));

        static (string, string) NoItems(string items) => ($"{{\"date\":\"2026-01-01\",\"items\":{items}}}", $"{{\"date\":\"2026-01-01\",\"items\":{items}}}");
    }

    public static string Answer(IEnumerable<string> buckets) => $"{{\"events\":[{string.Join(',', buckets)}],\"unknown\":1}}";

    public static string Bucket(DateOnly date, IEnumerable<string> releases) => $"{{\"date\":\"{date:yyyy-MM-dd}\",\"items\":[{string.Join(',', releases)}]}}";

    private static (string Json, string Readable) Bucket(Random rng, DateOnly date)
    {
        var releases = Enumerable.Range(0, rng.Next(8)).Select(_ => Release(rng, date)).ToArray();
        return (Bucket(date, releases.Select(release => release.Json)), Bucket(date, releases.Select(release => release.Readable)));
    }

    private static (string Json, string Readable) Release(Random rng, DateOnly date)
    {
        var fields = SettingsTestSupport.OddObject(rng, ("type", Types), ("title", Titles), ("series_id", ["\"s1\"", "\" s2 \"", "\"\"", "\" \"", "null", "5"]),
            ("season_number", Numbers), ("episode_number", Numbers), ("watched", ["true", "false", "false", "null", "\"true\"", "1"]),
            ("badges", Badges), ("air_time", WallClocks), ("poster_url", Posters), ("air_date", ["\"2001-01-01\"", "null"]))[1..^1];
        var release = $"\"content_id\":\"id{rng.Next(400)}\",{fields}";
        var at = new DateTime(date, new TimeOnly(rng.Next(24), rng.Next(60), rng.Next(60))).AddDays(rng.Next(-1, 2)).ToString("s", CultureInfo.InvariantCulture);
        return rng.Next(100) switch
        {
            < 20 => One($",\"air_at\":\"{at}Z\""),
            < 30 => One($",\"air_at\":\"{at}.1234567+05:30\""),
            < 40 => One($",\"air_at\":\"{at}-11:00\""),
            < 43 => One($",\"air_at\":\"{date:yyyy-MM-dd}T24:00:00Z\""),
            < 45 => One(",\"air_at\":null"),
            < 48 => ($"{{{release},\"air_at\":\"soon\"}}", $"{{{release}}}"),
            _ => One(""),
        };

        (string, string) One(string airing) => ($"{{{release}{airing}}}", $"{{{release}{airing}}}");
    }
}
