namespace Bale.Core.Tests;

/// <summary>src/Bale.Xbox compiles only for the console: what counts there is pinned by its source.</summary>
internal static class XboxSource
{
    internal static string Read(string path) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path)).ReplaceLineEndings("\n");

    /// <summary>From the line with <paramref name="signature"/> to the end of that member of a class.</summary>
    internal static string Method(string source, string signature)
    {
        var start = source.IndexOf(signature, StringComparison.Ordinal);
        Assert.True(start >= 0, signature);
        return source[start..source.IndexOf("\n    }", start, StringComparison.Ordinal)];
    }

    internal static void InOrder(string source, params string[] parts)
    {
        var from = 0;
        foreach (var part in parts)
        {
            var at = source.IndexOf(part, from, StringComparison.Ordinal);
            Assert.True(at >= 0, "out of order or missing: " + part);
            from = at + part.Length;
        }
    }
}
