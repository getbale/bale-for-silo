using System.Reflection;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Profiles;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// What a client does with a login, its account and its profiles, so that one test can drive <see cref="SiloClient"/> and
/// the class it was (<see cref="SiloClientReference"/>) alike.
/// </summary>
internal interface ISessionClient : IDisposable
{
    long? MaxProfiles { get; }

    /// <summary>Who is signed in, until when and as which profile.</summary>
    object Login { get; }

    /// <summary>"refreshed" and "expired", as they were raised.</summary>
    IReadOnlyCollection<string> Events { get; }

    IPlayerCalls Player { get; }
    IMenuCalls Menu { get; }

    void Restore(string refreshToken, string? accessToken, DateTimeOffset? until, string? profileId = null, string? proof = null);
    void SignIn(string accessToken, string refreshToken);
    void UseProfile(string? profileId);
    void Forget();
    Task<bool> ResumeAsync(string refreshToken);
    Task<Account?> GetAccountAsync(CancellationToken cancellationToken = default);
    Task<IReadOnlyList<Profile>> GetProfilesAsync(CancellationToken cancellationToken = default);
    /// <summary>Closes the profile, asks whether it can come back, and lets it.</summary>
    Task<(bool Verified, bool Reopened)> ReopenAsync();
    Task SignOutAsync();
}

internal sealed class SessionClient : ISessionClient
{
    private readonly SiloClient _client;
    private readonly System.Collections.Concurrent.ConcurrentQueue<string> _events = new();

    public SessionClient(Uri server, ClientIdentity identity, TimeProvider time, Func<Task>? navigate = null)
    {
        _client = new(server, identity, time: time, onSessionExpired: _ => navigate?.Invoke() ?? Task.CompletedTask);
        _client.TokensRefreshed += (_, _) => _events.Enqueue("refreshed");
        _client.SessionExpired += (_, _) => _events.Enqueue("expired");
    }

    public long? MaxProfiles => _client.Profiles.MaxProfiles;
    public object Login => (_client.AccessToken, _client.RefreshToken, _client.AccessTokenExpiresAt, _client.ProfileId, _client.ProfileToken,
        _client.IsSignedIn, _client.Account);
    public IReadOnlyCollection<string> Events => _events;
    public IPlayerCalls Player => new PlayerCalls(_client.Playback, () => PlayerCalls.Scope(() => _client.ProfileId, _client.ProfileToken));
    public IMenuCalls Menu => new MenuCalls(_client);
    public void Restore(string refreshToken, string? accessToken, DateTimeOffset? until, string? profileId, string? proof) =>
        _client.RestoreSession(refreshToken, accessToken, until, profileId, proof);
    public void SignIn(string accessToken, string refreshToken) =>
        _client.SignIn(new TokenPair { AccessToken = accessToken, RefreshToken = refreshToken, ExpiresIn = 3600, User = new Account { Id = "other" } });
    public void UseProfile(string? profileId) => _client.UseProfile(profileId);
    public void Forget() => _client.ForgetSession();
    public Task<bool> ResumeAsync(string refreshToken) => _client.ResumeAsync(refreshToken);
    public Task<Account?> GetAccountAsync(CancellationToken cancellationToken) => _client.GetAccountAsync(cancellationToken);
    public Task<IReadOnlyList<Profile>> GetProfilesAsync(CancellationToken cancellationToken) => _client.GetProfilesAsync(cancellationToken);
    public async Task<(bool, bool)> ReopenAsync()
    {
        var closed = _client.CloseProfileForSwitch()!;
        return (await closed.VerifyAsync(default), closed.TryReopen());
    }
    public Task SignOutAsync() => _client.SignOutAsync();
    public void Dispose() => _client.Dispose();
}

/// <summary>Today's class. Its generated models are copied into the plain types, member by member of these.</summary>
internal sealed class SessionClientReference : ISessionClient
{
    private readonly SiloClientReference _client;
    private readonly System.Collections.Concurrent.ConcurrentQueue<string> _events = new();

    public SessionClientReference(Uri server, ClientIdentity identity, TimeProvider time, Func<Task>? navigate = null)
    {
        _client = new(server, identity, time: time, onSessionExpired: _ => navigate?.Invoke() ?? Task.CompletedTask);
        _client.TokensRefreshed += (_, _) => _events.Enqueue("refreshed");
        _client.SessionExpired += (_, _) => _events.Enqueue("expired");
    }

    public long? MaxProfiles => _client.Profiles.MaxProfiles;
    public object Login => (_client.AccessToken, _client.RefreshToken, _client.AccessTokenExpiresAt, _client.ProfileId, _client.ProfileToken,
        _client.IsSignedIn, Copy<Account>(_client.Account));
    public IReadOnlyCollection<string> Events => _events;
    public IPlayerCalls Player => new PlayerCallsReference(_client.Playback, () => PlayerCalls.Scope(() => _client.ProfileId, _client.ProfileToken));
    public IMenuCalls Menu => new MenuCallsReference(_client);
    public void Restore(string refreshToken, string? accessToken, DateTimeOffset? until, string? profileId, string? proof) =>
        _client.RestoreSession(refreshToken, accessToken, until, profileId, proof);
    public void SignIn(string accessToken, string refreshToken) =>
        _client.SignIn(new() { AccessToken = accessToken, RefreshToken = refreshToken, ExpiresIn = 3600, User = new() { Id = "other" } });
    public void UseProfile(string? profileId) => _client.UseProfile(profileId);
    public void Forget() => _client.ForgetSession();
    public Task<bool> ResumeAsync(string refreshToken) => _client.ResumeAsync(refreshToken);
    public async Task<Account?> GetAccountAsync(CancellationToken cancellationToken) => Copy<Account>(await _client.GetAccountAsync(cancellationToken));
    public async Task<IReadOnlyList<Profile>> GetProfilesAsync(CancellationToken cancellationToken) =>
        (await _client.GetProfilesAsync(cancellationToken)).Select(profile => Copy<Profile>(profile)!).ToArray();
    public async Task<(bool, bool)> ReopenAsync()
    {
        var closed = _client.CloseProfileForSwitch()!;
        return (await closed.VerifyAsync(default), closed.TryReopen());
    }

    /// <summary>
    /// Without the generated client's own exception for a server that stayed busy. The class only meant to catch the server's
    /// refusal, which this was too; the login was forgotten all the same.
    /// </summary>
    public async Task SignOutAsync()
    {
        try
        {
            await _client.SignOutAsync();
        }
        catch (AggregateException busy) when (busy.InnerExceptions[^1] is ApiException) { }
    }

    public void Dispose() => _client.Dispose();

    /// <summary>The members both types have, of which each plain type must have all.</summary>
    internal static T? Copy<T>(object? from) where T : class, new()
    {
        if (from is null) return null;
        var copy = new T();
        var plain = typeof(T).Namespace!.StartsWith("Bale.Core.Api", StringComparison.Ordinal) ? from.GetType() : typeof(T);
        foreach (var name in plain.GetProperties().Select(member => member.Name))
        {
            var target = Member(typeof(T), name);
            var value = Member(from.GetType(), name).GetValue(from);
            var type = Nullable.GetUnderlyingType(target.PropertyType) ?? target.PropertyType;
            target.SetValue(copy, value is Enum ? Enum.Parse(type, value.ToString()!) : value is Api.Models.Account ? Copy<Account>(value) : value);
        }
        return copy;
    }

    private static PropertyInfo Member(Type type, string name) =>
        type.GetProperty(name) ?? throw new InvalidOperationException($"{type} has no {name}.");
}
