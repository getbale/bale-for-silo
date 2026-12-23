using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Api;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Browse;
using Bale.Core.Profiles;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core;

/// <summary>
/// One Silo server plus the signed-in session on it. Requests made through <see cref="Api"/>
/// carry the current access token and acting profile automatically.
/// </summary>
public sealed partial class SiloClient : IDisposable
{
    /// <summary>Renew the access token this long before it expires.</summary>
    private static readonly TimeSpan RefreshMargin = TimeSpan.FromMinutes(2);

    private readonly SiloConnection _connection;
    private readonly Native.BaleCoreApi _native;
    /// <summary>The same server without the login: for what this device asks, such as the login's renewal.</summary>
    private readonly Native.BaleCoreApi _device;
    private readonly ClientIdentity _identity;
    private readonly TimeProvider _time;
    private readonly Func<SiloClient, Task>? _onSessionExpired;
    private readonly SemaphoreSlim _refreshLock = new(1, 1);
    private DateTimeOffset? _accessTokenExpiresAt;
    private TaskCompletionSource? _sessionExpiry;
    private long _accountGeneration;
    private long _playbackProfileGeneration;

    /// <param name="onSessionExpired">Finish root sign-in navigation before failed requests reach page error handlers.</param>
    public SiloClient(Uri server, ClientIdentity identity, HttpMessageHandler? transport = null, TimeProvider? time = null,
        Func<SiloClient, Task>? onSessionExpired = null, int detailBackdropWidth = 1920)
    {
        _time = time ?? TimeProvider.System;
        _identity = identity;
        _onSessionExpired = onSessionExpired;
        _connection = new SiloConnection(server, identity, CurrentCredentialsAsync, transport, RefreshRejectedCredentialsAsync);
        _native = new Native.BaleCoreApi(ServerAddress.ToBaseUrl(server),
            (profile, rejected, cancellationToken) => CaptureHeadersAsync(server, profile, rejected, cancellationToken));
        _device = new Native.BaleCoreApi(ServerAddress.ToBaseUrl(server), SiloRequestHeaders.All(identity));
        DeviceLogin = new DeviceLoginFlow(_device, time);
        Settings = new Settings.PlaybackSettingsFeed(_native, () => ProfileId is { Length: > 0 } profile ? Server.AbsoluteUri + "\n" + profile : null);
        Browse = new BrowseFeed(_connection.Api, server)
        {
            ActiveProfileId = () => ProfileId,
        };
        Landing = new LandingFeed(_native, Settings);
        Grids = new GridFeed(_native);
        Calendar = new CalendarFeed(_native, Settings);
        LibraryBrowse = new LibraryBrowseFeed(_native);
        HomeSections = new Settings.HomeSections.HomeSectionsFeed(_native);
        Detail = new DetailFeed(_native, _connection.Api, Browse, detailBackdropWidth);
        Requests = new Requests.RequestsFeed(_connection.Api, _time);
        SubtitleSettings = new Settings.SubtitleSettingsFeed(_native, () => ProfileId is { Length: > 0 } profile ? Server.AbsoluteUri + "\n" + profile : null);
        Playback = new Playback.PlaybackClient(_connection.Api, _connection.RequestAdapter, _connection.Http, server, CapturePlaybackScope,
            CaptureHeadersAsync)
        {
            BufferingQualityMode = () => Settings.BufferingQuality.Value,
        };
        Profiles = new Profiles.ProfileRepository(_native, () => Interlocked.Read(ref _accountGeneration), id =>
        {
            if (ProfileId == id) UseProfile(null);
        });
    }

    public Uri Server => _connection.Server;

    public SiloApiClient Api => _connection.Api;

    public DeviceLoginFlow DeviceLogin { get; }

    public BrowseFeed Browse { get; }

    /// <summary>The landing pages' rows, read and held by Rust.</summary>
    public LandingFeed Landing { get; }

    /// <summary>The grid pages' cards, read and held by Rust.</summary>
    public GridFeed Grids { get; }

    public LibraryBrowseFeed LibraryBrowse { get; }

    /// <summary>Settings › Appearance › Home sections: the profile's Home layout, saved on the server.</summary>
    public Settings.HomeSections.HomeSectionsFeed HomeSections { get; }

    public CalendarFeed Calendar { get; }

    public DetailFeed Detail { get; }

    public Requests.RequestsFeed Requests { get; }

    /// <summary>Playback settings (auto-play) for the active profile on this device.</summary>
    public Settings.PlaybackSettingsFeed Settings { get; }

    /// <summary>Settings › Subtitles: the profile's subtitle preferences and appearance (Detail's and Up Next's Auto read them).</summary>
    public Settings.SubtitleSettingsFeed SubtitleSettings { get; }

    public Playback.PlaybackClient Playback { get; }

    public Profiles.ProfileRepository Profiles { get; }

    public string? AccessToken { get; private set; }

    /// <summary>Persist this to resume the session on next launch. It rotates on every refresh.</summary>
    public string? RefreshToken { get; private set; }

    public Account? Account { get; private set; }

    /// <summary>The household profile browsing and playback act as. Null lets the server pick its default.</summary>
    public string? ProfileId { get; private set; }

    /// <summary>Proof of the PIN for a locked profile. Store only in secure storage, never the PIN itself.</summary>
    public string? ProfileToken { get; private set; }

    public DateTimeOffset? AccessTokenExpiresAt => _accessTokenExpiresAt;

    public bool IsSignedIn => AccessToken is not null || RefreshToken is not null;

    /// <summary>Raised when the refresh token rotates, so the app can save the new one.</summary>
    public event EventHandler? TokensRefreshed;

    /// <summary>A refresh rejected the credentials (400/401/403). Tokens are already cleared; keep the server.</summary>
    public event EventHandler? SessionExpired;

    /// <summary>
    /// Restores local credentials without a network request (MainTvActivity.kt). Even a legacy install
    /// with only a refresh token enters the picker/shell; its first API request performs the refresh.
    /// </summary>
    public void RestoreSession(string refreshToken, string? accessToken = null, DateTimeOffset? accessTokenExpiresAt = null,
        string? profileId = null, string? profileToken = null)
    {
        _sessionExpiry = null;
        Interlocked.Increment(ref _accountGeneration);
        Profiles.Management.End();
        Requests.Reset();
        LibraryBrowse.RatingSources.Reset();
        Settings.Reset();
        SubtitleSettings.Reset();
        RefreshToken = refreshToken;
        AccessToken = accessToken;
        _accessTokenExpiresAt = accessTokenExpiresAt ?? _time.GetUtcNow();
        Account = null;
        ProfileId = profileId;
        ProfileToken = profileId is null ? null : profileToken;
    }

    /// <summary>Adopts the tokens from an approved device login or a password login.</summary>
    public void SignIn(TokenPair tokens, string? profileId = null, string? profileToken = null)
    {
        _sessionExpiry = null;
        Interlocked.Increment(ref _accountGeneration);
        Profiles.Management.End();
        Requests.Reset();
        LibraryBrowse.RatingSources.Reset();
        Settings.Reset();
        SubtitleSettings.Reset();
        AccessToken = tokens.AccessToken;
        RefreshToken = tokens.RefreshToken;
        _accessTokenExpiresAt = ExpiresAt(tokens.ExpiresIn);
        Account = tokens.User;
        ProfileId = profileId;
        ProfileToken = profileToken;
    }

    /// <summary>
    /// Resumes a saved session. Returns false when the server no longer accepts the refresh token,
    /// in which case the user has to pair again.
    /// </summary>
    public async Task<bool> ResumeAsync(string refreshToken, CancellationToken cancellationToken = default)
    {
        TokenPair? refreshed;
        try
        {
            refreshed = await RequestRefreshAsync(refreshToken, cancellationToken).ConfigureAwait(false);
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

    /// <summary>The account name shown under Who's watching; loading it isn't a startup gate.</summary>
    public async Task<Account?> GetAccountAsync(CancellationToken cancellationToken = default)
    {
        Account = await _native.CallAsync("account.me", Native.BaleCoreApiJson.Default.Account, cancellationToken).ConfigureAwait(false);
        return Account;
    }

    /// <summary>The household profiles on this account, for a "Who's watching?" screen.</summary>
    public async Task<IReadOnlyList<Profile>> GetProfilesAsync(CancellationToken cancellationToken = default)
    {
        return await Profiles.ListAsync(cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// Apple b5c73e3a: after a request made as <paramref name="requestProfileId"/> failed with <paramref name="error"/>,
    /// whether that profile was deleted. Only a 404 not_found while a profile is active re-reads the list; a failed
    /// re-read, or a profile chosen meanwhile, answers false.
    /// </summary>
    public async Task<bool> ActiveProfileWasDeletedAsync(Exception error, string? requestProfileId, CancellationToken cancellationToken = default)
    {
        if (string.IsNullOrEmpty(requestProfileId) || !DeletedProfileRecovery.IsNotFound(error)) return false;
        IReadOnlyList<Profile> profiles;
        try
        {
            profiles = await GetProfilesAsync(cancellationToken).ConfigureAwait(false);
        }
        catch (Exception ex) when (ex is not OperationCanceledException)
        {
            return false;
        }

        return ProfileId == requestProfileId && DeletedProfileRecovery.ActiveProfileMissing(profiles, requestProfileId);
    }

    /// <summary>Acts as this profile; null clears selection. New locked picks need <see cref="VerifyPinAsync"/>.</summary>
    public void UseProfile(string? profileId) => SetProfile(profileId, null);

    private void SetProfile(string? profileId, string? proof)
    {
        Interlocked.Increment(ref _playbackProfileGeneration);
        Requests.Reset();
        LibraryBrowse.RatingSources.Reset();
        Settings.Reset();
        SubtitleSettings.Reset();
        ProfileId = profileId;
        ProfileToken = proof;
    }

    /// <summary>Closes the viewer and keeps its proof in memory for one attempt to cancel Switch Profile.</summary>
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

    /// <summary>AuthService.swift reopenProfile: only the account and selection that opened the picker can return.</summary>
    public sealed class ClosedProfile
    {
        private readonly SiloClient _client;
        private readonly string _id;
        private readonly string? _proof;
        private readonly long _account;
        private readonly long _selection;
        private int _attempted;
        private bool _verified;

        internal ClosedProfile(SiloClient client, string id, string? proof, long account, long selection)
        {
            _client = client;
            _id = id;
            _proof = proof;
            _account = account;
            _selection = selection;
        }

        public string ProfileId => _id;

        private bool CanReopen() => _client.IsSignedIn && _client.ProfileId is null
            && _account == Interlocked.Read(ref _client._accountGeneration)
            && _selection == Interlocked.Read(ref _client._playbackProfileGeneration);

        public async Task<bool> VerifyAsync(CancellationToken cancellationToken)
        {
            if (Interlocked.Exchange(ref _attempted, 1) != 0 || !CanReopen()) return false;
            cancellationToken.ThrowIfCancellationRequested();
            // The account-level picker list does not check the acting profile. The libraries route
            // uses the viewer gate, which rejects a deleted profile or stale PIN proof.
            var libraries = await _client._native.CallAsync("account.libraries", Native.BaleCoreApiJson.Default.UserLibraryArray, cancellationToken,
                profile: new ProfileRequestOption(_id, _proof, CanReopen)).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            return _verified = libraries is not null && CanReopen();
        }

        /// <summary>Commit on the caller's navigation turn, after confirming the same picker is still open.</summary>
        public bool TryReopen()
        {
            if (!_verified || !CanReopen()) return false;
            _client.SetProfile(_id, _proof);
            return true;
        }
    }

    /// <summary>Checks a locked profile's PIN and, when it's right, acts as that profile.</summary>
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

    /// <summary>Ends the session on the server (best effort) and forgets it locally.</summary>
    public async Task SignOutAsync(CancellationToken cancellationToken = default)
    {
        try
        {
            if (IsSignedIn)
            {
                await _native.RunAsync("session.logout", cancellationToken).ConfigureAwait(false);
            }
        }
        catch (Exception e) when (e is ApiException or HttpRequestException or OperationCanceledException or JsonException)
        {
            // Offline and already revoked sessions must still sign out locally, also when a proxy answers with a page of its own.
        }
        finally
        {
            ForgetSession();
        }
    }

    /// <summary>Forgets credentials locally without a logout request, including after session expiry.</summary>
    public void ForgetSession()
    {
        Interlocked.Increment(ref _accountGeneration);
        Profiles.Management.End();
        Requests.Reset();
        LibraryBrowse.RatingSources.Reset();
        Settings.Reset();
        SubtitleSettings.Reset();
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
        _native.Dispose();
        _device.Dispose();
        _connection.Dispose();
        _refreshLock.Dispose();
    }

    /// <summary>
    /// Debug only (the Rust HTTP spike, docs/rust-port.md): the exact headers this client would send to
    /// <paramref name="uri"/> for the current playback profile, bearer token included, without sending
    /// anything. Credentials: never log or persist the result.
    /// </summary>
    public Task<IReadOnlyList<KeyValuePair<string, string>>> CaptureRequestHeadersAsync(Uri uri, CancellationToken cancellationToken) =>
        CaptureHeadersAsync(uri, CapturePlaybackScope().Request, null, cancellationToken);

    /// <summary>
    /// The headers this client would send to <paramref name="uri"/> for <paramref name="profile"/> (null: the
    /// acting one): the Silo client headers, bearer token and profile proof, by the rules of
    /// <see cref="SiloRequestHandler"/>, without sending anything. For the requests Rust sends. Credentials.
    /// <paramref name="rejectedAccessToken"/>, the bearer a 401 rejected, first refreshes the session
    /// unless another request already rotated that token.
    /// </summary>
    /// <returns>Without a bearer when nobody is signed in, or not anymore after the refresh.</returns>
    internal async Task<IReadOnlyList<KeyValuePair<string, string>>> CaptureHeadersAsync(Uri uri, ProfileRequestOption? profile,
        string? rejectedAccessToken, CancellationToken cancellationToken)
    {
        RequestCredentials? credentials = null;
        if (rejectedAccessToken is not null)
        {
            // A 401 on the Rust transport: the same refresh-once rule as SiloRequestHandler.
            credentials = await RefreshRejectedCredentialsAsync(rejectedAccessToken, cancellationToken).ConfigureAwait(false);
        }
        else
        {
            profile?.CheckCurrent();
            if (!SiloRequestHandler.IsAnonymousAuth(uri)) credentials = await CurrentCredentialsAsync(cancellationToken).ConfigureAwait(false);
        }
        if (credentials is not { AccessToken.Length: > 0 }) return SiloRequestHeaders.All(_identity);
        profile?.CheckCurrent();
        return SiloRequestHeaders.All(_identity, credentials, profile);
    }

    private Playback.PlaybackRequestScope CapturePlaybackScope()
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

    /// <summary>
    /// The request option for <paramref name="profileId"/> while it is still the acting profile: requests made with it
    /// carry that profile and its PIN proof and fail once the account or the profile changes, as playback's do. Null when
    /// another profile acts now or nobody is signed in.
    /// </summary>
    internal ProfileRequestOption? CaptureProfileScope(string profileId) =>
        IsSignedIn && !string.IsNullOrWhiteSpace(profileId) && ProfileId == profileId ? CapturePlaybackScope().Request : null;

    /// <summary>Runs a call of bale-core as <paramref name="profile"/> (<see cref="CaptureProfileScope"/>), also after a renewed login.</summary>
    internal Task<T> CallAsAsync<T>(ProfileRequestOption profile, string name, JsonTypeInfo<T> resultType, CancellationToken cancellationToken) =>
        _native.CallAsync(name, resultType, cancellationToken, profile: profile);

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
    // (including invalid/forbidden refresh tokens), never an outage, proves the session is dead. What a proxy or another
    // host says is no such rejection, and arrives as a JsonException (native/bale-core/src/account_calls/session.rs).
    private static bool RejectsRefresh(ApiException error) => error.ResponseStatusCode is 400 or 401 or 403;

    /// <summary>
    /// One refresh at a time; requests that queue behind it reuse its result. It goes on when the page that asked for it is
    /// left (silo-apple HTTPClient.swift runs it detached): the server may have renewed the login by then, and its answer
    /// would be lost.
    /// </summary>
    private async Task RefreshNowAsync(CancellationToken cancellationToken, string? rejectedAccessToken = null)
    {
        await _refreshLock.WaitAsync(cancellationToken).ConfigureAwait(false);
        await RefreshInTurnAsync(rejectedAccessToken).WaitAsync(cancellationToken).ConfigureAwait(false);
    }

    /// <summary>The refresh of whoever holds the lock, which it releases.</summary>
    private async Task RefreshInTurnAsync(string? rejectedAccessToken)
    {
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
                var refreshed = await RequestRefreshAsync(current, CancellationToken.None).ConfigureAwait(false);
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

    /// <returns>Null when the server answers with nothing.</returns>
    private async Task<TokenPair?> RequestRefreshAsync(string refreshToken, CancellationToken cancellationToken) =>
        await _device.CallAsync("session.refresh", Native.BaleCoreApiJson.Default.TokenPair, cancellationToken,
            arguments => arguments.WriteString("refresh_token", refreshToken)).ConfigureAwait(false);

    private void AdoptRefreshed(TokenPair refreshed, string previousRefreshToken)
    {
        AccessToken = refreshed.AccessToken;
        RefreshToken = refreshed.RefreshToken ?? previousRefreshToken;
        _accessTokenExpiresAt = ExpiresAt(refreshed.ExpiresIn);
        TokensRefreshed?.Invoke(this, EventArgs.Empty);
    }

    private DateTimeOffset? ExpiresAt(long? expiresInSeconds) =>
        expiresInSeconds is > 0 ? _time.GetUtcNow().AddSeconds(expiresInSeconds.Value) : null;
}
