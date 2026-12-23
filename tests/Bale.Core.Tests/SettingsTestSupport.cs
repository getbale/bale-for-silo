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

    /// <summary>
    /// The server's answer to a read of <paramref name="keys"/>, with odd rows and fields among the usual ones. Never what
    /// the generated client throws at: a fraction for a whole number of the model, or half a surrogate pair.
    /// </summary>
    /// <param name="values">What a row can have as its value, in JSON.</param>
    public static string OddValues(Random rng, string[] keys, string[] values)
    {
        string Pick(params string[] choices) => choices[rng.Next(choices.Length)];
        bool Chance(int percent) => rng.Next(100) < percent;

        string Row()
        {
            if (Chance(4)) return Pick("null", "1", "\"x\"", "[]", "true", "{}");
            var fields = new List<string>();
            void Add(string name, int present, Func<string> value)
            {
                if (Chance(present)) fields.Add($"\"{name}\":{value()}");
                if (Chance(3)) fields.Add($"\"{name}\":{Pick("null", value())}");
            }
            Add("key", 97, () => Chance(95) ? $"\"{Pick(keys)}\"" : Pick("null", "1", "\"x\"", "{}", $"\"{Pick(keys).ToUpperInvariant()}\""));
            Add("value", 95, () => Pick(values));
            Add("scope", 90, () => Pick("\"profile_device\"", "\"profile\"", "\"default\"", "\"Profile_Device\"", "null", "1", "{}"));
            Add("suggested_values", 20, () => Pick("[\"en\",\"\",\" \",null,\" ja \",1,true,{},\"en\",\"\\u00a0\"]", "[]", "null", "\"en\"", "{}"));
            Add("unknown", 10, () => Pick("[1,{\"value\":2}]", "1.5"));
            return "{" + string.Join(',', fields.OrderBy(_ => rng.Next())) + "}";
        }

        if (Chance(3)) return Pick("", "null", "[]", "\"x\"", "1", "{}", "{\"items\":null}", "{\"items\":{}}", "{\"items\":\"x\"}");
        var rows = string.Join(',', Enumerable.Range(0, rng.Next(10)).Select(_ => Row()));
        return $"{{\"items\":[{rows}],\"revision\":{Pick("3", "13", "14", "30", "null", "\"13\"", "{}")}}}";
    }
}

internal sealed class FakeSettingsMemory : ISettingsMemory
{
    public Dictionary<string, string> Values { get; } = new();
    public string? Read(string key) => Values.GetValueOrDefault(key);
    public void Write(string key, string value) => Values[key] = value;
}
