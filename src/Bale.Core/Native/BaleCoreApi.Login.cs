using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Auth;
using Bale.Core.Connection;

namespace Bale.Core.Native;

/// <summary>
/// The login that the calls carry (native/bale-core/src/sign_in.rs). Rust renews it, and gives it to its own requests; C# says
/// who signs in and which profile acts, and hears when the login was renewed or the session is over.
/// </summary>
internal sealed partial class BaleCoreApi
{
    /// <summary>Held around the short questions about the login, so that the session isn't closed under one of them.</summary>
    private readonly Lock _loginGate = new();
    private LoginKnown _known = new(0, false, null, null, null, default);
    private Action? _renewed;
    private Func<Task>? _ended;

    /// <summary>Who is signed in now. After <see cref="Dispose"/>, who was then.</summary>
    public LoginKnown Login => KnowLogin();

    /// <summary>Asks Rust again only when something changed: pages read this for every key.</summary>
    private unsafe LoginKnown KnowLogin()
    {
        lock (_loginGate)
        {
            if (_session.IsClosed) return _known;
            var version = _known.Version;
            // Version 0 is that of a login nobody has touched, which is what is known already.
            if (bale_core_login_known(_session, ref version, out var json, out var length) != 1) return _known;
            try
            {
                return _known = JsonSerializer.Deserialize(new ReadOnlySpan<byte>(json, checked((int)length)), BaleCoreApiJson.Default.LoginKnown)!;
            }
            finally
            {
                BaleCoreNative.Free(json, length);
            }
        }
    }

    /// <param name="refreshToken">A login that was saved. It is opened without asking the server.</param>
    public void RestoreLogin(string refreshToken, string? accessToken, DateTimeOffset? expiresAt, string? profile, string? proof) => ChangeLogin("restore", json =>
    {
        json.WriteString("refresh_token", refreshToken);
        json.WriteString("access_token", accessToken);
        if (expiresAt is { } end) json.WriteNumber("expires_at", end.ToUnixTimeMilliseconds());
        json.WriteString("profile", profile);
        json.WriteString("proof", proof);
    });

    /// <param name="tokens">Of somebody who has just signed in.</param>
    public void SignIn(TokenPair tokens, string? profile, string? proof) => ChangeLogin("sign_in", json =>
    {
        json.WritePropertyName("tokens");
        JsonSerializer.Serialize(json, tokens, BaleCoreApiJson.Default.TokenPair);
        json.WriteString("profile", profile);
        json.WriteString("proof", proof);
    });

    public void ForgetLogin() => ChangeLogin("forget");

    /// <param name="proof">That the profile's PIN was given.</param>
    public void UseProfile(string? profile, string? proof) => ChangeLogin("use_profile", json =>
    {
        json.WriteString("profile", profile);
        json.WriteString("proof", proof);
    });

    /// <summary>
    /// The app works with this client from now on (native/bale-core/src/app_session.rs): a login that was saved is opened with
    /// it, and what becomes of the login is saved.
    /// </summary>
    public void BecomeOpen() => ChangeLogin("become_open");

    /// <summary>The server ended the session, which is saved for the account.</summary>
    /// <returns>Whether the sign-in page has to open: not twice, and not for a client that the app has left.</returns>
    public bool Expire() => ChangeLogin("expire", null, BaleCoreApiJson.Default.Boolean);

    /// <summary>How many profiles the account has; nothing happens once the app works with another client.</summary>
    public void RecordProfileCount(int count) => ChangeLogin("profile_count", json => json.WriteNumber("count", count));

    /// <summary>Keeps the login in this file from now on, for the command-line tool. False: nobody is signed in.</summary>
    public bool KeepInFile(string path) => ChangeLogin("keep_in_file", json => json.WriteString("path", path), BaleCoreApiJson.Default.Boolean);

    /// <returns>What <see cref="ReopenProfile"/> needs; null when there is no way back.</returns>
    public LoginClosed? CloseProfile() => ChangeLogin("close_profile", null, BaleCoreApiJson.Default.LoginClosed);

    /// <summary>Asks the server whether the closed profile may be opened again. Once: false after that.</summary>
    public Task<bool> VerifyClosedProfileAsync(LoginViewer since, CancellationToken cancellationToken) =>
        CallAsync("login.verify_closed", BaleCoreApiJson.Default.Boolean, cancellationToken, json => since.Write(json, "since"));

    public bool ReopenProfile(LoginViewer since) => ChangeLogin("reopen", json => since.Write(json, "since"), BaleCoreApiJson.Default.Boolean);

    /// <summary>
    /// The headers of a request that C# or a player's stream sends, once the login is renewed if it has to be. Without a login
    /// they name only the device. Credentials: never log them.
    /// </summary>
    /// <param name="rejected">The bearer that the server has just refused.</param>
    public async Task<IReadOnlyList<KeyValuePair<string, string>>> HeadersAsync(Uri uri, ProfileRequestOption? profile, string? rejected,
        CancellationToken cancellationToken)
    {
        var headers = await CallAsync("login.headers", BaleCoreApiJson.Default.StringArrayArray, cancellationToken, json =>
        {
            json.WriteString("path", uri.AbsolutePath);
            json.WriteString("rejected", rejected);
        }, profile).ConfigureAwait(false);
        return Array.ConvertAll(headers, header => KeyValuePair.Create(header[0], header[1]));
    }

    /// <summary>From here on this hears what the login does by itself, from any thread.</summary>
    /// <param name="renewed">Runs before any call goes on with the renewed login.</param>
    /// <param name="ended">The server ended the session. No call fails before the task is over.</param>
    public unsafe void ListenToLogin(Action renewed, Func<Task> ended)
    {
        (_renewed, _ended) = (renewed, ended);
        // Weak and never freed: a renewal under way outlives the client, and then finds nobody.
        var self = GCHandle.ToIntPtr(GCHandle.Alloc(this, GCHandleType.Weak));
        if (bale_core_login_listen(_session, &OnLoginChanged, self) != 0) throw new BaleCoreException("The API session has no login.");
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static void OnLoginChanged(nint context, nint ended)
    {
        var api = GCHandle.FromIntPtr(context).Target as BaleCoreApi;
        if (ended != 0)
        {
            _ = ShowEndAsync(api, ended);
            return;
        }
        try { api?._renewed?.Invoke(); }
        catch { /* The login is good, whatever came of saving it. Nothing may unwind into Rust. */ }
    }

    private static async Task ShowEndAsync(BaleCoreApi? api, nint ended)
    {
        try
        {
            if (api?._ended is { } show) await show().ConfigureAwait(false);
        }
        catch { /* The session is over all the same. */ }
        finally { bale_core_login_end_shown(ended); }
    }

    /// <param name="change">The name in abi_api/login.rs.</param>
    internal void ChangeLogin(string change, Action<Utf8JsonWriter>? members = null) =>
        ChangeLogin(change, members, BaleCoreApiJson.Default.JsonElement);

    /// <returns>What it answers. After <see cref="Dispose"/> nothing changes any more.</returns>
    internal unsafe T? ChangeLogin<T>(string change, Action<Utf8JsonWriter>? members, JsonTypeInfo<T> resultType)
    {
        var wanted = Json(json =>
        {
            json.WriteString("do", change);
            members?.Invoke(json);
        });
        byte* answer;
        nuint length;
        int result;
        lock (_loginGate)
        fixed (byte* data = wanted)
        {
            if (_session.IsClosed) return default;
            result = bale_core_login_change(_session, data, (nuint)wanted.Length, out answer, out length);
            if (result is not (0 or 1)) throw new BaleCoreException("The login could not be changed.");
        }
        try
        {
            var text = new ReadOnlySpan<byte>(answer, checked((int)length));
            return result == 0 ? JsonSerializer.Deserialize(text, resultType) : throw new BaleCoreException(Encoding.UTF8.GetString(text));
        }
        finally { BaleCoreNative.Free(answer, length); }
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_login_change(SessionHandle session, byte* json, nuint length, out byte* answer, out nuint answerLength);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_login_known(SessionHandle session, ref ulong version, out byte* json, out nuint length);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_login_listen(SessionHandle session, delegate* unmanaged[Cdecl]<nint, nint, void> hear, nint context);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_login_end_shown(nint ended);
}

/// <summary>What everybody may know of a login (sign_in.rs's <c>Known</c>).</summary>
/// <param name="ExpiresAt">When its tokens end, in Unix milliseconds.</param>
internal sealed record LoginKnown(ulong Version, bool IsSignedIn, Account? Account, string? Profile, long? ExpiresAt, LoginViewer Viewer);

/// <summary>One account with one selected profile: another one has other numbers.</summary>
internal readonly record struct LoginViewer(ulong Account, ulong Selection)
{
    public void Write(Utf8JsonWriter json, string name)
    {
        json.WriteStartObject(name);
        json.WriteNumber("account", Account);
        json.WriteNumber("selection", Selection);
        json.WriteEndObject();
    }
}

/// <summary>A profile that was closed, and who acts since.</summary>
internal sealed record LoginClosed(LoginViewer Since, string Profile);
