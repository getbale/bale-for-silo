using System.Text.RegularExpressions;

namespace Bale.Core.Tests;

/// <summary>Which commands the debug server says it has, and where a repeated query key is refused (native/bale-app/src/debug_server/routes.rs).</summary>
internal static partial class DebugRoutes
{
    /// <summary>What a request for nothing it knows is told.</summary>
    internal static string All { get; } = "routes: " + string.Join(", ", List("ROUTES"));

    internal static IReadOnlyList<string> KeysOnce { get; } = List("ONCE");

    private static string[] List(string name)
    {
        var source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "debug-server-src", "routes.rs"));
        var list = source[source.IndexOf($"const {name}: ", StringComparison.Ordinal)..];
        return [.. Quoted().Matches(list[..list.IndexOf("\n];", StringComparison.Ordinal)]).Select(match => match.Groups[1].Value)];
    }

    [GeneratedRegex("\"([^\"]+)\"")]
    private static partial Regex Quoted();
}
