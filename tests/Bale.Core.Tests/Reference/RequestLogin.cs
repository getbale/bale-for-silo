namespace Bale.Core.Tests.Reference;

/// <summary>What a signed-in request carried: the bearer token and, for profile-scoped endpoints, the acting profile.</summary>
internal sealed record RequestCredentials(string AccessToken, string? ProfileId = null, string? ProfileToken = null);

/// <summary>Whose request it was, while the app's own code put the headers on it (now native/bale-core/src/sign_in/viewer.rs).</summary>
internal sealed class ActingProfile(string? profileId = null, string? profileToken = null, Func<bool>? isCurrent = null)
{
    /// <summary>Names no profile, but keeps the proof of the session's.</summary>
    public static ActingProfile AccountKeepingProof() => new() { KeepsSessionToken = true };

    public string? ProfileId { get; } = profileId;
    public string? ProfileToken { get; } = profileToken;
    public bool KeepsSessionToken { get; private init; }
    public bool IsCurrent => isCurrent?.Invoke() != false;

    public void CheckCurrent()
    {
        if (!IsCurrent) throw new OperationCanceledException("The profile management account changed.");
    }
}

internal sealed record ActingViewer(string? AccountId, string ProfileId, ActingProfile Request);

/// <summary>The login's headers as <c>SiloRequestHeaders</c> made them before Rust did.</summary>
internal static class RequestLogin
{
    public static bool IsAnonymousAuth(Uri? request) =>
        request?.AbsolutePath is { } path
        && (path.EndsWith("/api/v2/auth/refresh", StringComparison.Ordinal)
            || path.Contains("/api/v2/auth/device/", StringComparison.Ordinal));

    /// <param name="profile">Null: the profile that <paramref name="credentials"/> act as.</param>
    public static IEnumerable<KeyValuePair<string, string>> Headers(RequestCredentials credentials, ActingProfile? profile)
    {
        yield return new("Authorization", "Bearer " + credentials.AccessToken);
        if (Present("X-Profile-Id", profile is null ? credentials.ProfileId : profile.ProfileId) is { } id) yield return id;
        if (Present("X-Profile-Token", profile is null || profile.KeepsSessionToken ? credentials.ProfileToken : profile.ProfileToken) is { } proof)
            yield return proof;
    }

    private static KeyValuePair<string, string>? Present(string name, string? value) =>
        string.IsNullOrWhiteSpace(value) ? null : new(name, value);
}
