namespace Bale.Core.Connection;

/// <summary>
/// The headers a request to a Silo server says its sender with, as plain lists for the requests Rust sends. Header names
/// match Silo's official clients.
/// </summary>
internal static class SiloRequestHeaders
{
    /// <summary>
    /// What the library of the generated client called itself (Kiota's UserAgentHandler) when the app sent its requests with
    /// it. It stays the same without that library: servers have seen Bale under this name.
    /// </summary>
    public const string UserAgent = "kiota-dotnet/2.1.2";

    /// <summary>All of them, in the order the generated client sent them.</summary>
    /// <param name="credentials">Null for a request without a login, which then doesn't say whose profile it is for either.</param>
    /// <param name="profile">As in <see cref="Login"/>.</param>
    public static IReadOnlyList<KeyValuePair<string, string>> All(ClientIdentity identity, RequestCredentials? credentials = null,
        ProfileRequestOption? profile = null)
    {
        var headers = new List<KeyValuePair<string, string>> { new("User-Agent", UserAgent) };
        headers.AddRange(Device(identity));
        if (credentials is not null) headers.AddRange(Login(credentials, profile));
        return headers;
    }

    /// <summary>
    /// For what a server tells everyone. The request says nothing about who asks, and wants the server's own answer, not a
    /// proxy's copy.
    /// </summary>
    public static IReadOnlyList<KeyValuePair<string, string>> Uncached { get; } =
        new KeyValuePair<string, string>[] { new("Cache-Control", "no-store, no-cache") };

    /// <summary>
    /// Requests that carry no login: a refresh must not wait on itself, and re-pairing must still work after a refresh's 401.
    /// </summary>
    public static bool IsAnonymousAuth(Uri? request) =>
        request?.AbsolutePath is { } path
        && (path.EndsWith("/api/v2/auth/refresh", StringComparison.Ordinal)
            || path.Contains("/api/v2/auth/device/", StringComparison.Ordinal));

    /// <summary>Which install of Bale this is.</summary>
    public static IEnumerable<KeyValuePair<string, string>> Device(ClientIdentity identity)
    {
        yield return new("X-Silo-Device-Id", identity.DeviceId);
        yield return new("X-Silo-Device-Name", identity.DeviceName);
        yield return new("X-Silo-Device-Platform", identity.Platform);
        yield return new("X-Silo-Client", identity.ClientName);
        if (Present("X-Silo-Client-Version", identity.ClientVersion) is { } version) yield return version;
        if (Present("X-Silo-Client-Build", identity.ClientBuild) is { } build) yield return build;
        if (Present("X-Silo-Client-Channel", identity.ClientChannel) is { } channel) yield return channel;
        if (Present("X-Silo-Client-Family", identity.ClientFamily) is { } family) yield return family;
    }

    /// <summary>Whose request it is. Credentials: never log them.</summary>
    /// <param name="profile">Null: the profile that <paramref name="credentials"/> act as.</param>
    public static IEnumerable<KeyValuePair<string, string>> Login(RequestCredentials credentials, ProfileRequestOption? profile)
    {
        yield return new("Authorization", "Bearer " + credentials.AccessToken);
        if (Present("X-Profile-Id", profile is null ? credentials.ProfileId : profile.ProfileId) is { } id) yield return id;
        if (Present("X-Profile-Token", profile is null || profile.KeepsSessionToken ? credentials.ProfileToken : profile.ProfileToken) is { } proof)
            yield return proof;
    }

    private static KeyValuePair<string, string>? Present(string name, string? value) =>
        string.IsNullOrWhiteSpace(value) ? null : new(name, value);
}
