using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.Settings.HomeSections;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed slice 21 (Customize Home: config JSON, override rule, editor) against
/// the C# originals in <c>Reference/HomeSectionsReference.cs</c> (docs/rust-port.md).
/// </summary>
public class RustPortHomeSectionsDifferentialTests
{
    private static readonly string[] Titles =
    [
        "", " ", "\u00a0\u3000", "A", "a", " A ", "Trending", "TRENDING", "ıa", "Ia", "ia", "İ", "i\u0307", "ſ", "S", "s",
        "ᾳ", "ᾼ", "ß", "ẞ", "Σς", "σΣ", "😀", "e\u0301", "É", "\u200b", "\u0085x", "K", "\u212a", "𐐀", "𐐨",
    ];

    private static readonly string[] Types =
    [
        "", "_", "collection", "Collection", "user_collection", "LIBRARY_collection", "trending", "TRENDING", "recently_added",
        "__because_YOU__watched_", "ıx_ǆa", "ᾳΣ_ßß", "😀a_𐐀B_𐐨C", "e\u0301_İI", "\u212aey", " x _ Y",
    ];

    private static readonly string[] Names =
    [
        "filter_library_ids", "user_collection_id", "library_collection_id", "a", "B", "", "é", "e\u0301", "\uff5e", "😀", "\ue000", "<&>", "x\"y",
        "\\u0061", "window",
    ];

    private static readonly string[] Numbers =
    [
        "0", "-0", "1", "3", "2", "-5", "1.0", "1.50", "1e2", "1E+5", "1e400", "-0.0", "9223372036854775807",
        "9223372036854775808", "-9223372036854775808", "123456789012345678901234567890",
    ];

    private static readonly string[] BadJson =
    [
        "", " ", "\u00a0", "null", "1", "\"x\"", "[]", "[1,2]", "true", "{", "}", "{}x", "{\"a\":1,}", "{\"a\" 1}", "{a:1}", "{'a':1}",
        "{\"a\":01}", "{\"a\":1.}", "{\"a\":+1}", "{\"a\":NaN}", "{\"a\":\"\t\"}", "{\"a\":\"\\x\"}", "{\"a\":\"\\u12g4\"}", "/**/{}",
        "{\"a\":[1,]}", "\ufeff{}", "{\"a\":\"\\ud800\"}", "{\"\\udc00\":1}", "\"\\ud800\"", "{\"user_collection_id\":\"\\ud83d\"}",
        "{\"a\":\"\\ud800\\u0041\"}", "{\"a\":\"\\ud83d\\ude00\"}", "{}\0", "\u00a0{}", "\v{}",
    ];

    private static T Pick<T>(Random random, IReadOnlyList<T> values) => values[random.Next(values.Count)];

    private static string Space(Random random) => random.Next(6) switch { 0 => " ", 1 => "\r\n\t", _ => "" };

    /// <summary>A JSON string token, with each character as it is or escaped one way or another.</summary>
    private static string Token(Random random, string text)
    {
        var token = new StringBuilder("\"");
        foreach (var c in text)
        {
            if (c is '"' or '\\') token.Append('\\').Append(c);
            else if (c == '/' && random.Next(2) == 0) token.Append("\\/");
            else if (c < 0x20 || (!char.IsSurrogate(c) && random.Next(8) == 0))
                token.Append("\\u").Append(((int)c).ToString(random.Next(2) == 0 ? "x4" : "X4", CultureInfo.InvariantCulture));
            else token.Append(c);
        }
        return token.Append('"').ToString();
    }

    private static string RandomText(Random random)
    {
        const string alphabet = "aZ9 <>&'\"+`\\/\b\t\n\f\r\u0001\u001f\u007f\u0080\u00a0é\u2028\ufffd\uffff=@{}[]";
        var text = new StringBuilder();
        for (var left = random.Next(8); left > 0; left--)
            text.Append(random.Next(8) == 0 ? "😀" : alphabet[random.Next(alphabet.Length)].ToString());
        return text.ToString();
    }

    private static string RandomValue(Random random, int depth) => random.Next(depth > 3 ? 5 : 8) switch
    {
        0 => Pick(random, ["true", "false", "null"]),
        1 or 2 => Pick(random, Numbers),
        3 or 4 => Token(random, random.Next(3) == 0 ? "" : RandomText(random)),
        5 => RandomObject(random, depth + 1),
        6 => "[" + string.Join(",", Enumerable.Range(0, random.Next(5)).Select(_ => Space(random) + Pick(random, Numbers) + Space(random))) + "]",
        _ => "[" + string.Join(",", Enumerable.Range(0, random.Next(4)).Select(_ => Space(random) + RandomValue(random, depth + 1))) + Space(random) + "]",
    };

    private static string RandomObject(Random random, int depth = 0) =>
        "{" + Space(random) + string.Join(",", Enumerable.Range(0, random.Next(6)).Select(_ =>
            Space(random) + Token(random, Pick(random, Names)) + Space(random) + ":" + Space(random) + RandomValue(random, depth) + Space(random))) + "}";

    private static string RandomJson(Random random)
    {
        var json = random.Next(12) == 0 ? Pick(random, BadJson) : Space(random) + RandomObject(random) + Space(random);
        if (random.Next(15) != 0 || json.Length == 0) return json;
        // Damaged text: both sides must agree on whether it still is JSON.
        var at = random.Next(json.Length);
        return char.IsSurrogate(json[at]) ? json : json.Remove(at, 1);
    }

    /// <summary>The result, or the type of exception it ends with.</summary>
    private static object? Outcome<T>(Func<T> run)
    {
        try { return run(); }
        catch (Exception error) when (error is JsonException or InvalidOperationException or ArgumentException) { return error.GetType(); }
    }

    [Fact]
    public void ConfigJsonMatchesReference()
    {
        var random = new Random(21);
        var inputs = new List<string?>(BadJson) { null };
        foreach (var depth in new[] { 63, 64, 65, 200 })
        {
            inputs.Add("{\"a\":" + new string('[', depth - 1) + new string(']', depth - 1) + "}");
            inputs.Add(string.Concat(Enumerable.Repeat("{\"a\":", depth)) + "1" + new string('}', depth));
        }
        inputs.AddRange(Enumerable.Range(0, 8000).Select(_ => RandomJson(random)));
        foreach (var json in inputs)
        {
            Assert.Equal(Outcome(() => ReferenceSectionConfig.Canonical(json)), Outcome(() => SectionConfig.Canonical(json)));
            var key = random.Next(2) == 0 ? "user_collection_id" : Pick(random, Names);
            Assert.Equal(Outcome(() => ReferenceSectionConfig.String(json, key)), Outcome(() => SectionConfig.String(json, key)));
        }
    }

    [Fact]
    public void EveryCharacterIsEscapedAsTheReferenceDoes()
    {
        var text = new StringBuilder();
        for (var c = 0; c <= 0xffff; c++) if (!char.IsSurrogate((char)c)) text.Append((char)c);
        text.Append("😀𐐀\U0010ffff");
        Assert.Equal(ReferenceSectionConfig.Single("é<k", text.ToString()), SectionConfig.Single("é<k", text.ToString()));
        Assert.Equal(ReferenceSectionConfig.Single("", ""), SectionConfig.Single("", ""));
    }

    /// <summary>
    /// A layout's configs are read as canonical JSON and go back as that, to the letter. What the generated client made of
    /// them is in HomeSectionsFeedTests.
    /// </summary>
    [Fact]
    public async Task WireValuesMatchReference()
    {
        var random = new Random(2121);
        // A layout with 1e400 is refused, as the generated client refuses it.
        var configs = Enumerable.Range(0, 1000).Select(_ => (string?)RandomObject(random))
            .Where(json => !json!.Contains("1e400", StringComparison.Ordinal)).Append("{}").Append(null).ToList();
        var entries = configs.Select((json, index) => $$"""{"id":"{{index}}","config":{{json ?? "null"}}}""");
        var answer = $$"""{"items":[{{string.Join(',', entries)}}]}""";
        using var server = new LoopbackApiServer(request => request.Method == "GET" ? (200, answer) : (204, ""));
        using var api = SettingsTestSupport.Connect(server);
        var feed = new HomeSectionsFeed(api);

        var layout = await feed.LoadAsync();
        var expected = configs.Select(ReferenceSectionConfig.Canonical).ToList();
        Assert.Equal(expected, layout.Rows.Select(row => row.Config));
        Assert.Equal(expected, layout.Saved.Select(entry => entry.Config));

        await feed.SaveAsync(layout.Saved);
        using var body = JsonDocument.Parse(server.Requests.Single(request => request.Method == "PUT").Body);
        Assert.Equal(expected, body.RootElement.GetProperty("overrides").EnumerateArray()
            .Select(entry => entry.TryGetProperty("config", out var config) ? config.GetRawText() : null));
    }

    /// <summary>
    /// Case mapping of every BMP character, through the two places that use it. Characters whose case pair is newer than
    /// this .NET's data differ (Rust has newer tables), so those few are left out.
    /// </summary>
    [Fact]
    public void CaseRulesMatchDotNetForEveryCharacter()
    {
        // Latin letters whose partner .NET's data doesn't have yet.
        int[] newer = [0x0277, 0x027c, 0xa7dd, 0xa7e2, 0xab4b, 0xab4c, 0xab6c, 0xab6d];
        var characters = Enumerable.Range(1, 0xffff).Where(c => !char.IsSurrogate((char)c) && !newer.Contains(c)).Select(c => (char)c).ToArray();
        var upper = characters.Select(c => new ProfileSectionRow("id", c.ToString(), "")).ToArray();
        var lower = characters.Select(c => new ProfileSectionRow("id", "x" + c, "")).ToArray();
        ProfileSectionRow.LoadFacts(upper);
        ProfileSectionRow.LoadFacts(lower);
        foreach (var row in upper.Concat(lower)) Assert.Equal(ReferenceSectionRow.DisplayTitle(row), row.DisplayTitle);

        // A hidden row titled with the character is reused for its upper and lower case form, or not.
        var hidden = characters.Where(c => char.ToUpperInvariant(c) != c || char.ToLowerInvariant(c) != c)
            .Select(c => new ProfileSectionRow(((int)c).ToString(CultureInfo.InvariantCulture), "t", "x" + c + "x") { Hidden = true }).ToArray();
        foreach (var chunk in hidden.Chunk(40))
        {
            foreach (var row in chunk)
            {
                foreach (var title in new[] { row.Title.ToUpperInvariant(), row.Title.ToLowerInvariant() })
                    Assert.Equal(new ReferenceHomeSectionsEditor(chunk, [], () => "new").AddRecipe("T", title, null),
                        new HomeSectionsEditor(chunk, [], () => "new").AddRecipe("T", title, null));
            }
        }
    }

    private static string? RandomConfig(Random random) => random.Next(8) switch
    {
        0 or 1 => null,
        2 => "{}",
        3 => Pick(random, ["{\"user_collection_id\":\"c1\"}", "{\"library_collection_id\":\"c1\"}", "{\"user_collection_id\":\"\",\"library_collection_id\":\"c2\"}"]),
        4 => "{\"window\":\"7d\",\"filter_library_ids\":[2,1,2]}",
        5 => "{\"filter_library_ids\":[1,2],\"window\":\"7d\"}",
        6 => random.Next(6) == 0 ? Pick(random, BadJson) : null,
        _ => RandomObject(random),
    };

    private static ProfileSectionRow RandomRow(Random random, string id) => new(id, Pick(random, Types), Pick(random, Titles))
    {
        DefaultTitle = Pick(random, Titles),
        Featured = random.Next(5) == 0,
        ItemLimit = Pick(random, new long[] { 20, 20, 20, 0, -1, 30 }),
        Hidden = random.Next(3) == 0,
        IsCustom = random.Next(3) == 0,
        Customized = random.Next(2) == 0,
        Position = random.Next(20) == 0 ? Pick(random, new[] { long.MaxValue, long.MinValue }) : random.Next(-2, 30),
        Config = RandomConfig(random),
    };

    private static List<ProfileSectionRow> RandomRows(Random random)
    {
        var unique = random.Next(4) > 0;
        return Enumerable.Range(0, random.Next(9)).Select(index =>
            RandomRow(random, unique ? "r" + index : Pick(random, ["r0", "r1", "R1", "", "é", "e\u0301", "😀"]))).ToList();
    }

    private static SectionOverrideEntry RandomSaved(Random random)
    {
        var id = Pick(random, ["", "r0", "r1", "r2", "r3", "r4", "o1", "o2", "😀"]);
        return new SectionOverrideEntry(id, Pick(random, ["", "", "r0", "r1", "r2", "r3", "r5", "gone", "é"]),
            random.Next(3) == 0 ? random.Next(-1, 20) : null, random.Next(2) == 0)
        {
            Removed = random.Next(4) == 0,
            SectionType = Pick(random, Types),
            Title = Pick(random, Titles),
            Featured = random.Next(3) switch { 0 => true, 1 => false, _ => null },
            ItemLimit = random.Next(2) == 0 ? random.Next(50) : null,
            IsUserAdded = random.Next(2) == 0,
            UserTitle = Pick(random, Titles),
            UserConfig = RandomConfig(random),
        };
    }

    private static Func<string> Counter()
    {
        var count = 0;
        return () => "new-" + ++count;
    }

    [Fact]
    public void OverridesMatchReference()
    {
        var random = new Random(212121);
        for (var i = 0; i < 6000; i++)
        {
            var baseline = RandomRows(random);
            var rows = baseline.ToList();
            for (var edits = random.Next(4); edits > 0; edits--)
            {
                switch (random.Next(4))
                {
                    case 0 when rows.Count > 1:
                        var from = random.Next(rows.Count);
                        var moved = rows[from];
                        rows.RemoveAt(from);
                        rows.Insert(random.Next(rows.Count + 1), moved);
                        break;
                    case 1 when rows.Count > 0:
                        rows.RemoveAt(random.Next(rows.Count));
                        break;
                    case 2 when rows.Count > 0:
                        var at = random.Next(rows.Count);
                        rows[at] = rows[at] with { Hidden = !rows[at].Hidden };
                        break;
                    default:
                        rows.Insert(random.Next(3) == 0 ? random.Next(rows.Count + 1) : rows.Count, RandomRow(random, "x" + edits));
                        break;
                }
            }
            var saved = Enumerable.Range(0, random.Next(6)).Select(_ => RandomSaved(random)).ToList();
            Assert.Equal(ReferenceProfileHomeLayout.Overrides(rows, baseline, saved, Counter()),
                ProfileHomeLayout.Overrides(rows, baseline, saved, Counter()));
            Assert.Equal(ReferenceProfileHomeLayout.NextAppendPosition(rows), ProfileHomeLayout.NextAppendPosition(rows));
        }
    }

    [Fact]
    public void RowFactsAndCollectionMatchingMatchReference()
    {
        var random = new Random(21212121);
        for (var i = 0; i < 3000; i++)
        {
            var rows = RandomRows(random);
            if (random.Next(2) == 0) ProfileSectionRow.LoadFacts(rows);
            foreach (var row in rows)
            {
                Assert.Equal(ReferenceSectionRow.DisplayTitle(row), row.DisplayTitle);
                Assert.Equal(Outcome(() => ReferenceSectionRow.UserCollectionId(row)), Outcome(() => row.UserCollectionId));
                Assert.Equal(Outcome(() => ReferenceSectionRow.LibraryCollectionId(row)), Outcome(() => row.LibraryCollectionId));
            }
            var id = Pick(random, ["c1", "c2", "", "x"]);
            var user = random.Next(2) == 0;
            Assert.Equal(Outcome(() => ReferenceProfileHomeLayout.MatchingCollectionRow(id, user, rows)),
                Outcome(() => ProfileHomeLayout.MatchingCollectionRow(id, user, rows)));
            Assert.Equal(Outcome(() => ReferenceProfileHomeLayout.PinnedCollectionRow(id, user, rows)),
                Outcome(() => ProfileHomeLayout.PinnedCollectionRow(id, user, rows)));
            Assert.Equal(ReferenceProfileHomeLayout.MakeCollectionRow("n", "T", id, user, i, 5, true),
                ProfileHomeLayout.MakeCollectionRow("n", "T", id, user, i, 5, true));
        }
    }

    [Fact]
    public void KnownFactsDoNotChangeEqualityAndFollowTheRowsFields()
    {
        var fresh = new ProfileSectionRow("a", "trending", " One ") { Config = "{\"user_collection_id\":\"c\"}" };
        var read = fresh with { };
        Assert.Equal("One", read.DisplayTitle);

        Assert.Equal(fresh, read);
        Assert.Equal(fresh.GetHashCode(), read.GetHashCode());
        Assert.Equal(fresh.ToString(), read.ToString());
        Assert.Equal("Two", (read with { Title = "Two" }).DisplayTitle);
        Assert.Equal("Trending", (read with { Title = "" }).DisplayTitle);
        Assert.Equal("Def", (read with { Title = "", DefaultTitle = "Def" }).DisplayTitle);
        Assert.Null((read with { Config = null }).UserCollectionId);
        Assert.Equal("c", (read with { Hidden = true }).UserCollectionId);
    }

    [Fact]
    public void EditorSequencesMatchReference()
    {
        var random = new Random(2100);
        for (var i = 0; i < 2000; i++)
        {
            var rows = RandomRows(random);
            // Equal rows: swapping them changes nothing.
            if (rows.Count > 1 && random.Next(6) == 0) rows[1] = rows[0] with { };
            var saved = Enumerable.Range(0, random.Next(4)).Select(_ => RandomSaved(random)).ToList();
            // An id that is taken already is the caller's mistake, but both sides must handle it alike.
            var repeated = random.Next(5) == 0;
            var expected = new ReferenceHomeSectionsEditor(rows, saved, repeated ? () => "r0" : Counter());
            var actual = new HomeSectionsEditor(rows, saved, repeated ? () => "r0" : Counter());
            IReadOnlyList<ProfileSectionRow> grabbed = rows;
            for (var step = 0; step < 12; step++)
            {
                var id = actual.Rows.Count > 0 && random.Next(10) > 0 ? Pick(random, actual.Rows).Id : "nope";
                var type = Pick(random, Types);
                var title = actual.Rows.Count > 0 && random.Next(2) == 0 ? Pick(random, actual.Rows).DisplayTitle : Pick(random, Titles);
                var config = RandomConfig(random);
                if (actual.Rows.Count > 0 && random.Next(2) == 0)
                {
                    var like = Pick(random, actual.Rows);
                    (type, config) = (like.SectionType, like.Config);
                }
                var offset = random.Next(2) == 0 ? 1 : -1;
                var flag = random.Next(2) == 0;
                var collection = Pick(random, ["c1", "c2", "c<3", "é"]);
                var before = actual.Rows;
                var (want, got) = random.Next(13) switch
                {
                    0 or 1 => (Outcome(() => expected.Move(id, offset)), Outcome(() => actual.Move(id, offset))),
                    2 => (expected.MoveToTop(id), actual.MoveToTop(id)),
                    3 => (expected.MoveToBottom(id), actual.MoveToBottom(id)),
                    4 or 5 => (expected.SetHidden(id, flag), actual.SetHidden(id, flag)),
                    6 => (expected.RemoveCustom(id), actual.RemoveCustom(id)),
                    7 or 8 => (Outcome(() => expected.AddRecipe(type, title, config)), Outcome(() => actual.AddRecipe(type, title, config))),
                    9 => (Outcome(() => expected.AddCollection(collection, title, flag)), Outcome(() => actual.AddCollection(collection, title, flag))),
                    10 => (Outcome(() => expected.IsRecipePresent(type, config)), Outcome(() => actual.IsRecipePresent(type, config))),
                    11 => (Outcome(() => expected.IsCollectionPresent(collection, flag)), Outcome(() => actual.IsCollectionPresent(collection, flag))),
                    _ => ((object?)expected.CanMove(id, offset), (object?)actual.CanMove(id, offset)),
                };
                Assert.Equal(want, got);
                Assert.Equal(expected.Rows, actual.Rows);
                Assert.Equal(expected.HasChanges, actual.HasChanges);
                // At most one record is new; the others are the instances there were.
                Assert.True(actual.Rows.Count(row => !before.Any(old => ReferenceEquals(old, row))) <= 1);
                switch (random.Next(12))
                {
                    case 0: grabbed = actual.Rows; break;
                    case 1: expected.Restore(grabbed); actual.Restore(grabbed); break;
                    case 2:
                        var overrides = expected.Overrides();
                        Assert.Equal(overrides, actual.Overrides());
                        expected.MarkSaved(overrides);
                        actual.MarkSaved(overrides);
                        break;
                }
            }
            Assert.Equal(expected.Overrides(), actual.Overrides());
        }
    }
}
