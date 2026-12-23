using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Bale.Core.Profiles;
using Microsoft.Kiota.Abstractions;
using Account = Bale.Core.Api.Models.Account;
using Profile = Bale.Core.Api.Models.Profile;
using TokenPair = Bale.Core.Api.Models.TokenPair;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// SiloClient as it was on the generated client, as far as it holds the login: the renewal and its rules, the account, the
/// profiles, the closed profile and the player's calls. Without the feeds, and what a change of the profile or the login resets
/// in them.
/// </summary>
internal sealed class SiloClientReference : IDisposable
{
    /// <summary>Renew the access token this long before it expires.</summary>
    private static readonly TimeSpan RefreshMargin = TimeSpan.FromMinutes(2);

    private readonly SiloConnection _connection;
    private readonly TimeProvider _time;
    private readonly Func<SiloClientReference, Task>? _onSessionExpired;
    private readonly SemaphoreSlim _refreshLock = new(1, 1);
    private DateTimeOffset? _accessTokenExpiresAt;
    private TaskCompletionSource? _sessionExpiry;
    private long _accountGeneration;
    private long _playbackProfileGeneration;

    public SiloClientReference(Uri server, ClientIdentity identity, HttpMessageHandler? transport = null, TimeProvider? time = null,
        Func<SiloClientReference, Task>? onSessionExpired = null)
    {
        _time = time ?? TimeProvider.System;
        _onSessionExpired = onSessionExpired;
        _connection = new SiloConnection(server, identity, CurrentCredentialsAsync, transport, RefreshRejectedCredentialsAsync);
        Profiles = new(_connection.Api, () => Interlocked.Read(ref _accountGeneration), id =>
        {
            if (ProfileId == id) UseProfile(null);
        });
        Playback = new(_connection.Api, _connection.RequestAdapter, _connection.Http, server, CapturePlaybackScope);
    }

    public SiloApiClient Api => _connection.Api;

    public Uri Server => _connection.Server;

    /// <summary>For requests without the generated client; the connection adds the login.</summary>
    public HttpClient Http => _connection.Http;

    public ProfileRepositoryReference Profiles { get; }

    public PlaybackClientReference Playback { get; }

    public string? AccessToken { get; private set; }

    public string? RefreshToken { get; private set; }

    public Account? Account { get; private set; }

    public string? ProfileId { get; private set; }

    public string? ProfileToken { get; private set; }

    public DateTimeOffset? AccessTokenExpiresAt => _accessTokenExpiresAt;

    public bool IsSignedIn => AccessToken is not null || RefreshToken is not null;

    public event EventHandler? TokensRefreshed;

    public event EventHandler? SessionExpired;

    public void RestoreSession(string refreshToken, string? accessToken = null, DateTimeOffset? accessTokenExpiresAt = null,
        string? profileId = null, string? profileToken = null)
    {
        _sessionExpiry = null;
        Interlocked.Increment(ref _accountGeneration);
        Profiles.Management.End();
        RefreshToken = refreshToken;
        AccessToken = accessToken;
        _accessTokenExpiresAt = accessTokenExpiresAt ?? _time.GetUtcNow();
        Account = null;
        ProfileId = profileId;
        ProfileToken = profileId is null ? null : profileToken;
    }

    public void SignIn(TokenPair tokens, string? profileId = null, string? profileToken = null)
    {
        _sessionExpiry = null;
        Interlocked.Increment(ref _accountGeneration);
        Profiles.Management.End();
        AccessToken = tokens.AccessToken;
        RefreshToken = tokens.RefreshToken;
        _accessTokenExpiresAt = ExpiresAt(tokens.ExpiresIn);
        Account = tokens.User;
        ProfileId = profileId;
        ProfileToken = profileToken;
    }

    public async Task<bool> ResumeAsync(string refreshToken, CancellationToken cancellationToken = default)
    {
        RefreshedTokens? refreshed;
        try
        {
            refreshed = await Api.Api.V2.Auth.Refresh.PostAsync(
                new RefreshSessionInputBody { RefreshToken = refreshToken },
                cancellationToken: cancellationToken).ConfigureAwait(false);
        }
        catch (ApiException e) when (RejectsRefresh(e))
        {
            await ExpireSessionAsync().ConfigureAwait(false);
            return false;
        }

        if (refreshed?.AccessToken is null)
        {
            throw new InvalidOperationException("The server returned an empty refresh response.");
        }

        _sessionExpiry = null;
        AdoptRefreshed(refreshed, refreshToken);
        await GetAccountAsync(cancellationToken).ConfigureAwait(false);
        return true;
    }

    public async Task<Account?> GetAccountAsync(CancellationToken cancellationToken = default)
    {
        Account = await Api.Api.V2.Account.Me.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
        return Account;
    }

    public async Task<IReadOnlyList<Profile>> GetProfilesAsync(CancellationToken cancellationToken = default)
    {
        return await Profiles.ListAsync(cancellationToken).ConfigureAwait(false);
    }

    public void UseProfile(string? profileId) => SetProfile(profileId, null);

    private void SetProfile(string? profileId, string? proof)
    {
        Interlocked.Increment(ref _playbackProfileGeneration);
        ProfileId = profileId;
        ProfileToken = proof;
    }

    public ClosedProfile? CloseProfileForSwitch()
    {
        var id = ProfileId;
        var proof = ProfileToken;
        var account = Interlocked.Read(ref _accountGeneration);
        UseProfile(null);
        return IsSignedIn && !string.IsNullOrEmpty(id)
            ? new(this, id, proof, account, Interlocked.Read(ref _playbackProfileGeneration))
            : null;
    }

    public sealed class ClosedProfile
    {
        private readonly SiloClientReference _client;
        private readonly string _id;
        private readonly string? _proof;
        private readonly long _account;
        private readonly long _selection;
        private int _attempted;
        private bool _verified;

        internal ClosedProfile(SiloClientReference client, string id, string? proof, long account, long selection)
        {
            _client = client;
            _id = id;
            _proof = proof;
            _account = account;
            _selection = selection;
        }

        private bool CanReopen() => _client.IsSignedIn && _client.ProfileId is null
            && _account == Interlocked.Read(ref _client._accountGeneration)
            && _selection == Interlocked.Read(ref _client._playbackProfileGeneration);

        public async Task<bool> VerifyAsync(CancellationToken cancellationToken)
        {
            if (Interlocked.Exchange(ref _attempted, 1) != 0 || !CanReopen()) return false;
            cancellationToken.ThrowIfCancellationRequested();
            // The account-level picker list does not check the acting profile. The libraries route
            // uses the viewer gate, which rejects a deleted profile or stale PIN proof.
            var libraries = await _client.Api.Api.V2.User.Libraries.GetAsync(config =>
                config.Options.Add(new ProfileRequestOption(_id, _proof, CanReopen)), cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            return _verified = libraries is not null && CanReopen();
        }

        public bool TryReopen()
        {
            if (!_verified || !CanReopen()) return false;
            _client.SetProfile(_id, _proof);
            return true;
        }
    }

    public async Task<bool> VerifyPinAsync(string profileId, string pin, CancellationToken cancellationToken = default)
    {
        var generation = Interlocked.Read(ref _accountGeneration);
        string? proof;
        try
        {
            proof = await Profiles.VerifyPinAsync(profileId, pin, cancellationToken).ConfigureAwait(false);
        }
        catch (ApiException e) when (e.ResponseStatusCode is 401 or 403)
        {
            return false;
        }

        if (proof is null || generation != Interlocked.Read(ref _accountGeneration))
        {
            return false;
        }

        // TvProfileSelectionViewModel.kt drops a late answer after Cancel or another profile pick.
        cancellationToken.ThrowIfCancellationRequested();
        SetProfile(profileId, proof);
        return true;
    }

    public async Task SignOutAsync(CancellationToken cancellationToken = default)
    {
        try
        {
            if (IsSignedIn)
            {
                await Api.Api.V2.Auth.Logout.PostAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            }
        }
        catch (Exception e) when (e is ApiException or HttpRequestException or OperationCanceledException)
        {
            // Offline and already revoked sessions must still sign out locally.
        }
        finally
        {
            ForgetSession();
        }
    }

    public void ForgetSession()
    {
        Interlocked.Increment(ref _accountGeneration);
        Profiles.Management.End();
        AccessToken = null;
        RefreshToken = null;
        _accessTokenExpiresAt = null;
        Account = null;
        ProfileId = null;
        ProfileToken = null;
    }

    public void Dispose()
    {
        Profiles.Management.End();
        _connection.Dispose();
        _refreshLock.Dispose();
    }

    private Bale.Core.Playback.PlaybackRequestScope CapturePlaybackScope()
    {
        if (!IsSignedIn || string.IsNullOrWhiteSpace(ProfileId))
            throw new InvalidOperationException("Playback needs a signed-in profile.");
        var generation = Interlocked.Read(ref _accountGeneration);
        var profileGeneration = Interlocked.Read(ref _playbackProfileGeneration);
        var profileId = ProfileId;
        // repository/SequencedPlayback.kt fences every playback mutation after a viewer/login change.
        return new(Account?.Id, profileId, new ProfileRequestOption(profileId, ProfileToken,
            () => generation == Interlocked.Read(ref _accountGeneration)
                && profileGeneration == Interlocked.Read(ref _playbackProfileGeneration) && ProfileId == profileId && IsSignedIn));
    }

    public ProfileRequestOption? CaptureProfileScope(string profileId) =>
        IsSignedIn && !string.IsNullOrWhiteSpace(profileId) && ProfileId == profileId ? CapturePlaybackScope().Request : null;

    private async Task<RequestCredentials?> CurrentCredentialsAsync(CancellationToken cancellationToken)
    {
        await ThrowIfSessionExpiredAsync().ConfigureAwait(false);
        if (NeedsRefresh())
        {
            await RefreshNowAsync(cancellationToken).ConfigureAwait(false);
        }

        await ThrowIfSessionExpiredAsync().ConfigureAwait(false);
        return AccessToken is null ? null : new RequestCredentials(AccessToken, ProfileId, ProfileToken);
    }

    private async Task<RequestCredentials?> RefreshRejectedCredentialsAsync(string rejectedAccessToken, CancellationToken cancellationToken)
    {
        // AuthInterceptorImpl.kt double-checks inside its refresh mutex: concurrent 401s reuse
        // an already-rotated token, and a late response after sign-out cannot restore credentials.
        await RefreshNowAsync(cancellationToken, rejectedAccessToken).ConfigureAwait(false);
        await ThrowIfSessionExpiredAsync().ConfigureAwait(false);
        return AccessToken is null ? null : new RequestCredentials(AccessToken, ProfileId, ProfileToken);
    }

    private bool NeedsRefresh() =>
        RefreshToken is not null && (AccessToken is null
            || _accessTokenExpiresAt is { } expiresAt && _time.GetUtcNow() >= expiresAt - RefreshMargin);

    private async Task ThrowIfSessionExpiredAsync()
    {
        if (Volatile.Read(ref _sessionExpiry) is { } expiry)
        {
            // TvAppNavigation.kt owns expiry outside every page. Even new requests must wait
            // for that root navigation, rather than race it with a page's own error state.
            await expiry.Task.ConfigureAwait(false);
            throw new ApiException("The session expired. Sign in again.") { ResponseStatusCode = 401 };
        }
    }

    private async Task ExpireSessionAsync()
    {
        var expiry = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        if (Interlocked.CompareExchange(ref _sessionExpiry, expiry, null) is { } existing)
        {
            await existing.Task.ConfigureAwait(false);
            return;
        }

        try
        {
            ForgetSession();
            SessionExpired?.Invoke(this, EventArgs.Empty);
            if (_onSessionExpired is not null)
            {
                await _onSessionExpired(this).ConfigureAwait(false);
            }
        }
        finally
        {
            expiry.TrySetResult();
        }
    }

    // AuthInterceptorImpl.kt shouldInvalidateSessionAfterRefreshFailure: only auth rejection
    // (including invalid/forbidden refresh tokens), never an outage, proves the session is dead.
    private static bool RejectsRefresh(ApiException error) => error.ResponseStatusCode is 400 or 401 or 403;

    /// <summary>One refresh at a time; requests that queue behind it reuse its result.</summary>
    private async Task RefreshNowAsync(CancellationToken cancellationToken, string? rejectedAccessToken = null)
    {
        await _refreshLock.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            await ThrowIfSessionExpiredAsync().ConfigureAwait(false);
            if (!NeedsRefresh() && (rejectedAccessToken is null || AccessToken != rejectedAccessToken || RefreshToken is null))
            {
                return;
            }

            var current = RefreshToken!;
            try
            {
                var refreshed = await Api.Api.V2.Auth.Refresh.PostAsync(
                    new RefreshSessionInputBody { RefreshToken = current },
                    cancellationToken: cancellationToken).ConfigureAwait(false);
                if (refreshed?.AccessToken is null)
                {
                    throw new InvalidOperationException("The server returned an empty refresh response.");
                }

                // AuthInterceptorImpl.kt: a sign-out/new sign-in while refresh was in flight owns
                // the credentials now; never resurrect the old session or overwrite its replacement.
                if (RefreshToken == current) AdoptRefreshed(refreshed, current);
            }
            catch (ApiException e) when (RejectsRefresh(e))
            {
                if (RefreshToken == current) await ExpireSessionAsync().ConfigureAwait(false);
                throw;
            }
        }
        finally
        {
            _refreshLock.Release();
        }
    }

    private void AdoptRefreshed(RefreshedTokens refreshed, string previousRefreshToken)
    {
        AccessToken = refreshed.AccessToken;
        RefreshToken = refreshed.RefreshToken ?? previousRefreshToken;
        _accessTokenExpiresAt = ExpiresAt(refreshed.ExpiresIn);
        TokensRefreshed?.Invoke(this, EventArgs.Empty);
    }

    private DateTimeOffset? ExpiresAt(long? expiresInSeconds) =>
        expiresInSeconds is > 0 ? _time.GetUtcNow().AddSeconds(expiresInSeconds.Value) : null;
}
