using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Browse;
using Bale.Core.Profiles;

namespace Bale.Core;

/// <summary>
/// One Silo server plus the signed-in session on it. Rust has the login (native/bale-core/src/sign_in.rs) and sends the requests
/// with it (<see cref="Native.BaleCoreApi"/>).
/// </summary>
public sealed partial class SiloClient : IDisposable
{
    private readonly Native.BaleCoreApi _native;
    /// <summary>The same server without the login, for signing in with a code.</summary>
    private readonly Native.BaleCoreApi _device;
    private readonly Func<SiloClient, Task>? _onSessionExpired;

    /// <param name="onSessionExpired">Finish root sign-in navigation before failed requests reach page error handlers.</param>
    public SiloClient(Uri server, ClientIdentity identity, Func<SiloClient, Task>? onSessionExpired = null, int detailBackdropWidth = 1920)
    {
        Server = server;
        _onSessionExpired = onSessionExpired;
        _native = Native.BaleCoreApi.ForViewer(ServerAddress.ToBaseUrl(server), identity);
        _native.ListenToLogin(() => TokensRefreshed?.Invoke(this, EventArgs.Empty), ShowSessionExpiredAsync);
        _device = new Native.BaleCoreApi(ServerAddress.ToBaseUrl(server), SiloRequestHeaders.All(identity));
        DeviceLogin = new DeviceLoginFlow(_device);
        Settings = new Settings.PlaybackSettingsFeed(_native, () => ProfileId is { Length: > 0 } profile ? Server.AbsoluteUri + "\n" + profile : null);
        Browse = new BrowseFeed(_native, server);
        Landing = new LandingFeed(_native, Settings);
        Grids = new GridFeed(_native);
        Calendar = new CalendarFeed(_native, Settings);
        LibraryBrowse = new LibraryBrowseFeed(_native);
        Detail = new DetailFeed(_native, detailBackdropWidth);
        Requests = new Requests.RequestsFeed(_native);
        SubtitleSettings = new Settings.SubtitleSettingsFeed(_native, () => ProfileId is { Length: > 0 } profile ? Server.AbsoluteUri + "\n" + profile : null);
        Playback = new Playback.PlaybackClient(_native, server, CapturePlaybackScope, CaptureHeadersAsync)
        {
            BufferingQualityMode = () => Settings.BufferingQuality.Value,
        };
        Profiles = new Profiles.ProfileRepository(_native);
    }

    public Uri Server { get; }

    public DeviceLoginFlow DeviceLogin { get; }

    public BrowseFeed Browse { get; }

    /// <summary>The landing pages' rows, read and held by Rust.</summary>
    public LandingFeed Landing { get; }

    /// <summary>The grid pages' cards, read and held by Rust.</summary>
    public GridFeed Grids { get; }

    public LibraryBrowseFeed LibraryBrowse { get; }

    public CalendarFeed Calendar { get; }

    public DetailFeed Detail { get; }

    public Requests.RequestsFeed Requests { get; }

    /// <summary>Playback settings (auto-play) for the active profile on this device.</summary>
    public Settings.PlaybackSettingsFeed Settings { get; }

    /// <summary>Settings › Subtitles: the profile's subtitle preferences and appearance (Detail's and Up Next's Auto read them).</summary>
    public Settings.SubtitleSettingsFeed SubtitleSettings { get; }

    public Playback.PlaybackClient Playback { get; }

    public Profiles.ProfileRepository Profiles { get; }

    /// <summary>Its calls, for the tests.</summary>
    internal Native.BaleCoreApi Calls => _native;

    public Account? Account => _native.Login.Account;

    /// <summary>The household profile browsing and playback act as. Null lets the server pick its default.</summary>
    public string? ProfileId => _native.Login.Profile;

    public DateTimeOffset? AccessTokenExpiresAt =>
        _native.Login.ExpiresAt is { } end ? DateTimeOffset.FromUnixTimeMilliseconds(end) : null;

    public bool IsSignedIn => _native.Login.IsSignedIn;

    /// <summary>
    /// Raised when the login was renewed. The app's own is saved by then (native/bale-core/src/app_session/renewed.rs). No request
    /// goes on with it before the handlers return.
    /// </summary>
    public event EventHandler? TokensRefreshed;

    /// <summary>A refresh rejected the credentials (400/401/403). Tokens are already cleared; keep the server.</summary>
    public event EventHandler? SessionExpired;

    /// <summary>
    /// Restores local credentials without a network request (MainTvActivity.kt). Even a legacy install
    /// with only a refresh token enters the picker/shell; its first API request performs the refresh.
    /// </summary>
    internal void RestoreSession(string refreshToken, string? accessToken = null, DateTimeOffset? accessTokenExpiresAt = null,
        string? profileId = null, string? profileToken = null)
    {
        ForgetReadChoices();
        _native.RestoreLogin(refreshToken, accessToken, accessTokenExpiresAt, profileId, profileToken);
    }

    /// <summary>Adopts the tokens from an approved device login or a password login.</summary>
    public void SignIn(TokenPair tokens, string? profileId = null, string? profileToken = null)
    {
        ForgetReadChoices();
        _native.SignIn(tokens, profileId, profileToken);
    }

    /// <summary>
    /// The app works with this client from now on, in the place of the one before. A login that <see cref="AppSession"/> prepared
    /// is opened with it, without a request; what becomes of the login is saved for its account.
    /// </summary>
    public void BecomeOpen() => _native.BecomeOpen();

    /// <summary>
    /// Somebody signed in on this server, which the app works with: a saved account that this is gets the new login, and anybody
    /// else is saved as another account. Throws when it can't be saved, or the app works with another server by now.
    /// </summary>
    /// <param name="ticket">For the login, which the sign-in page left with Rust.</param>
    public void KeepSignIn(long ticket)
    {
        ForgetReadChoices();
        Native.BaleCoreConnection.KeepSignIn(ticket);
    }

    /// <summary>The server ended the session. It is no sign-out: the account stays saved, and asks to sign in again.</summary>
    /// <returns>Whether the sign-in page has to open: not twice, and not for a client that the app has left.</returns>
    public bool Expire() => _native.Expire();

    /// <summary>How many profiles the account has, for the pages that show it without asking.</summary>
    public void RecordProfileCount(int count) => _native.RecordProfileCount(count);

    /// <summary>What was read for one account or profile isn't the next one's.</summary>
    private void ForgetReadChoices()
    {
        Requests.Reset();
        LibraryBrowse.RatingSources.Reset();
        Settings.Reset();
    }

    /// <summary>
    /// Resumes a saved session. Returns false when the server no longer accepts the refresh token,
    /// in which case the user has to pair again.
    /// </summary>
    internal async Task<bool> ResumeAsync(string refreshToken, CancellationToken cancellationToken = default)
    {
        var isTaken = await _native.CallAsync("login.resume", Native.BaleCoreApiJson.Default.Boolean, cancellationToken,
            json => json.WriteString("refresh_token", refreshToken)).ConfigureAwait(false);
        if (!isTaken) return false;
        await GetAccountAsync(cancellationToken).ConfigureAwait(false);
        return true;
    }

    /// <summary>
    /// Resumes the session that <see cref="KeepInFile"/> kept, and acts as its profile. The file gets every renewed login, the
    /// one of this renewal too. False when the server doesn't take it any more.
    /// </summary>
    public async Task<bool> ResumeFromFileAsync(string path, CancellationToken cancellationToken = default)
    {
        var isTaken = await _native.CallAsync("login.resume_from_file", Native.BaleCoreApiJson.Default.Boolean, cancellationToken,
            json => json.WriteString("path", path)).ConfigureAwait(false);
        if (!isTaken) return false;
        await GetAccountAsync(cancellationToken).ConfigureAwait(false);
        return true;
    }

    /// <summary>Keeps the login of whoever is signed in in a file that only this user can read. False: nobody is.</summary>
    public bool KeepInFile(string path) => _native.KeepInFile(path);

    /// <summary>The server whose session such a file holds; null when it holds none.</summary>
    public static Uri? ServerOfFile(string path) =>
        ServerAddress.TryParse(Native.BaleCoreConnection.ServerOfFile(path) ?? string.Empty, out var server) ? server : null;

    /// <summary>The account name shown under Who's watching; loading it isn't a startup gate.</summary>
    public async Task<Account?> GetAccountAsync(CancellationToken cancellationToken = default) =>
        await _native.CallAsync("account.me", Native.BaleCoreApiJson.Default.Account, cancellationToken).ConfigureAwait(false);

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

    /// <summary>Acts as this profile; null clears selection.</summary>
    /// <param name="proof">Of its PIN, for a profile that has one: the server gave it for the right digits.</param>
    public void UseProfile(string? profileId, string? proof = null)
    {
        ForgetReadChoices();
        _native.UseProfile(profileId, proof);
    }

    /// <summary>Closes the viewer and keeps its proof in memory for one attempt to cancel Switch Profile.</summary>
    public ClosedProfile? CloseProfileForSwitch()
    {
        ForgetReadChoices();
        return _native.CloseProfile() is { } closed ? new(this, closed) : null;
    }

    /// <summary>AuthService.swift reopenProfile: only the account and selection that opened the picker can return.</summary>
    public sealed class ClosedProfile
    {
        private readonly SiloClient _client;
        private readonly Native.LoginClosed _closed;

        internal ClosedProfile(SiloClient client, Native.LoginClosed closed) => (_client, _closed) = (client, closed);

        public string ProfileId => _closed.Profile;

        /// <summary>Asks the server, once, whether it may be opened again: it may be deleted, or its PIN changed.</summary>
        public Task<bool> VerifyAsync(CancellationToken cancellationToken) =>
            _client._native.VerifyClosedProfileAsync(_closed.Since, cancellationToken);

        /// <summary>Commit on the caller's navigation turn, after confirming the same picker is still open.</summary>
        public bool TryReopen()
        {
            if (!_client._native.ReopenProfile(_closed.Since)) return false;
            _client.ForgetReadChoices();
            return true;
        }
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
        ForgetReadChoices();
        _native.ForgetLogin();
    }

    public void Dispose()
    {
        _native.ForgetHousehold();
        _native.Dispose();
        _device.Dispose();
    }

    /// <summary>
    /// Debug only (the Rust HTTP spike, docs/rust-port.md): the exact headers this client would send to
    /// <paramref name="uri"/> for the current playback profile, bearer token included, without sending
    /// anything. Credentials: never log or persist the result.
    /// </summary>
    public Task<IReadOnlyList<KeyValuePair<string, string>>> CaptureRequestHeadersAsync(Uri uri, CancellationToken cancellationToken) =>
        CaptureHeadersAsync(uri, CapturePlaybackScope().Request, null, cancellationToken);

    /// <summary>
    /// The headers this client would send to <paramref name="uri"/> for <paramref name="profile"/> (null: the acting one),
    /// without sending anything. Credentials.
    /// <paramref name="rejectedAccessToken"/>, the bearer a 401 rejected, first refreshes the session
    /// unless another request already rotated that token.
    /// </summary>
    /// <returns>Without a bearer when nobody is signed in, or not anymore after the refresh.</returns>
    internal Task<IReadOnlyList<KeyValuePair<string, string>>> CaptureHeadersAsync(Uri uri, ProfileRequestOption? profile,
        string? rejectedAccessToken, CancellationToken cancellationToken) =>
        _native.HeadersAsync(uri, profile, rejectedAccessToken, cancellationToken);

    private Playback.PlaybackRequestScope CapturePlaybackScope()
    {
        var login = _native.Login;
        if (!login.IsSignedIn || string.IsNullOrWhiteSpace(login.Profile))
            throw new InvalidOperationException("Playback needs a signed-in profile.");
        // repository/SequencedPlayback.kt fences every playback mutation after a viewer/login change.
        return new(login.Account?.Id, login.Profile, ProfileRequestOption.Of(login.Viewer,
            () => _native.Login is { IsSignedIn: true, Profile: not null } now && now.Viewer == login.Viewer));
    }

    /// <summary>
    /// The request option for <paramref name="profileId"/> while it is still the acting profile: requests made with it
    /// carry that profile and its PIN proof and fail once the account or the profile changes, as playback's do. Null when
    /// another profile acts now or nobody is signed in.
    /// </summary>
    internal ProfileRequestOption? CaptureProfileScope(string profileId) =>
        IsSignedIn && !string.IsNullOrWhiteSpace(profileId) && ProfileId == profileId ? CapturePlaybackScope().Request : null;

    /// <summary>
    /// The server refused to renew the login, which is forgotten already. TvAppNavigation.kt owns expiry outside every page: the
    /// requests that wait fail once this is over, so that the sign-in page comes before a page's own error.
    /// </summary>
    private async Task ShowSessionExpiredAsync()
    {
        ForgetReadChoices();
        SessionExpired?.Invoke(this, EventArgs.Empty);
        if (_onSessionExpired is not null) await _onSessionExpired(this).ConfigureAwait(false);
    }
}
