using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>What the tests of the settings feeds share.</summary>
internal static class SettingsTestSupport
{
    /// <summary>Calls without a login to a Silo server that is at <c>/silo</c> of its host.</summary>
    public static BaleCoreApi Connect(LoopbackApiServer server) => new(ServerAddress.ToBaseUrl(new Uri(server.Uri, "silo/")),
        (_, _) => Task.FromResult<IReadOnlyList<KeyValuePair<string, string>>>(Array.Empty<KeyValuePair<string, string>>()));

    /// <summary>Waits until the server got <paramref name="count"/> requests, which it need not have answered.</summary>
    public static async Task AllAskedAsync(LoopbackApiServer server, int count)
    {
        for (var waited = 0; server.Requests.Length < count; waited++)
        {
            Assert.True(waited < 1000, $"The server got {server.Requests.Length} of {count} requests.");
            await Task.Delay(10);
        }
    }

    /// <summary>The viewer's mode for a stream that keeps buffering.</summary>
    public static void PlayWith(SiloClient client, BufferingQualityMode mode) => client.Playback.BufferingQualityMode = () => mode;

    /// <summary>
    /// The server's answer to a read of <paramref name="keys"/>, with odd rows and fields among the usual ones. Never what
    /// the generated client throws at: a fraction for a whole number of the model, or half a surrogate pair.
    /// </summary>
    /// <param name="values">What a row can have as its value, in JSON.</param>
    public static string OddValues(Random rng, string[] keys, string[] values)
    {
        var usual = Enumerable.Repeat(keys, 10).SelectMany(all => all).Select(key => $"\"{key}\"");
        string[] keyValues = [.. usual, "1", "\"x\"", "{}", $"\"{keys[0].ToUpperInvariant()}\""];
        return OddItems(rng, 9, _ => OddObject(rng, ("key", keyValues), ("value", values),
            ("scope", ["\"profile_device\"", "\"profile\"", "\"default\"", "\"Profile_Device\"", "null", "1", "{}"]),
            ("suggested_values", ["[\"en\",\"\",\" \",null,\" ja \",1,true,{},\"en\",\"\\u00a0\"]", "[]", "null", "\"en\"", "{}"]),
            ("unknown", ["[1,{\"value\":2}]", "1.5"])),
            extra: $",\"revision\":{new[] { "3", "13", "14", "30", "null", "\"13\"", "{}" }[rng.Next(7)]}");
    }

    /// <summary>An answer with a list of up to <paramref name="most"/> entries, now and then something else entirely.</summary>
    /// <param name="extra">More of the answer's fields, after a comma.</param>
    public static string OddItems(Random rng, int most, Func<int, string> entry, string name = "items", string extra = "")
    {
        string[] odd = ["", "null", "[]", "\"x\"", "1", "{}", $"{{\"{name}\":null}}", $"{{\"{name}\":{{}}}}", $"{{\"{name}\":\"x\"}}"];
        return rng.Next(100) < 3 ? odd[rng.Next(odd.Length)] : $"{{\"{name}\":{OddList(rng, most, entry)}{extra}}}";
    }

    /// <summary>A list in JSON; now and then an entry is no object.</summary>
    public static string OddList(Random rng, int most, Func<int, string> entry)
    {
        string[] odd = ["null", "1", "\"x\"", "[]", "true", "{}"];
        return "[" + string.Join(',', Enumerable.Range(0, rng.Next(most + 1)).Select(index => rng.Next(100) < 3 ? odd[rng.Next(odd.Length)] : entry(index))) + "]";
    }

    /// <summary>An object in JSON; now and then a field is missing or there twice.</summary>
    /// <param name="fields">Each with the values it can have, in JSON.</param>
    public static string OddObject(Random rng, params (string Name, string[] Values)[] fields)
    {
        var members = new List<string>();
        foreach (var (name, values) in fields)
        {
            if (rng.Next(100) < 96) members.Add($"\"{name}\":{values[rng.Next(values.Length)]}");
            if (rng.Next(100) < 3) members.Add($"\"{name}\":{(rng.Next(2) == 0 ? "null" : values[rng.Next(values.Length)])}");
        }
        return "{" + string.Join(',', members.OrderBy(_ => rng.Next())) + "}";
    }
}

internal sealed class FakeSettingsMemory : ISettingsMemory
{
    public Dictionary<(string Setting, string Viewer), string> Values { get; } = new();
    public string? Read(string setting, string viewer) => Values.GetValueOrDefault((setting, viewer));
    public void Write(string setting, string viewer, string value) => Values[(setting, viewer)] = value;
}
