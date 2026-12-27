namespace Bale.Core.Connection;

/// <summary>
/// The headers a request to a Silo server says its sender with, as plain lists for the requests Rust sends. Header names
/// match Silo's official clients.
/// </summary>
internal static class SiloRequestHeaders
{
    /// <summary>
    /// The app, its version, the console and how the build got there ("Bale/0.2.9032 (Xbox One S; sideload)"), for the
    /// user's own server, which shows it in its activity log and playback sessions. A request that leaves the server names
    /// only the product (<c>api.rs</c>, <c>http.rs</c>), and so do pictures and the probes of a server nobody chose yet. The
    /// console's own name isn't in it: people put their names there.
    /// </summary>
    public static string UserAgent(ClientIdentity identity)
    {
        var product = Token(identity.ClientName) is { Length: > 0 } name ? name : "Bale";
        if (Token(identity.ClientVersion) is { Length: > 0 } version) product += "/" + version;
        var about = new[] { identity.DeviceModel ?? identity.Platform, identity.ClientChannel }.Select(Comment).Where(part => part.Length > 0);
        return string.Join("; ", about) is { Length: > 0 } comment ? $"{product} ({comment})" : product;
    }

    /// <summary>The characters of a product name or version that HTTP allows there.</summary>
    private static string Token(string? value) =>
        string.Concat((value ?? string.Empty).Where(letter => char.IsAsciiLetterOrDigit(letter) || letter is '.' or '-' or '_' or '+'));

    /// <summary>Plain text for the part in brackets, without the characters that would end it.</summary>
    private static string Comment(string? value) =>
        string.Concat((value ?? string.Empty).Where(letter => letter is >= ' ' and <= '~' and not ('(' or ')' or '\\' or ';'))).Trim();

    /// <summary>All of them, in the order the generated client sent them. Rust adds the login (native/bale-core/src/sign_in/headers.rs).</summary>
    public static IReadOnlyList<KeyValuePair<string, string>> All(ClientIdentity identity)
    {
        var headers = new List<KeyValuePair<string, string>> { new("User-Agent", UserAgent(identity)) };
        headers.AddRange(Device(identity));
        return headers;
    }

    /// <summary>
    /// For what a server tells everyone. The request says nothing about who asks, and wants the server's own answer, not a
    /// proxy's copy.
    /// </summary>
    public static IReadOnlyList<KeyValuePair<string, string>> Uncached { get; } =
        new KeyValuePair<string, string>[] { new("Cache-Control", "no-store, no-cache") };

    /// <summary>Which install of Bale this is.</summary>
    public static IEnumerable<KeyValuePair<string, string>> Device(ClientIdentity identity)
    {
        yield return new("X-Silo-Device-Id", identity.DeviceId);
        // A start resolves this device's own settings (the audio language) by this name, not by the one above (playback-api.md).
        yield return new("X-Device-ID", identity.DeviceId);
        yield return new("X-Silo-Device-Name", identity.DeviceName);
        yield return new("X-Silo-Device-Platform", identity.Platform);
        yield return new("X-Silo-Client", identity.ClientName);
        if (Present("X-Silo-Client-Version", identity.ClientVersion) is { } version) yield return version;
        if (Present("X-Silo-Client-Build", identity.ClientBuild) is { } build) yield return build;
        if (Present("X-Silo-Client-Channel", identity.ClientChannel) is { } channel) yield return channel;
        if (Present("X-Silo-Client-Family", identity.ClientFamily) is { } family) yield return family;
    }

    private static KeyValuePair<string, string>? Present(string name, string? value) =>
        string.IsNullOrWhiteSpace(value) ? null : new(name, value);
}
