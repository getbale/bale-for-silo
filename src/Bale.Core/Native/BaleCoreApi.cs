using System.Buffers;
using System.Net.Http;
using System.Net.Sockets;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Auth;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Core.Profiles;

namespace Bale.Core.Native;

/// <summary>
/// The Silo API calls that run in Rust (native/bale-core/src/abi_api.rs; docs/rust-port.md, "Page data"). The login stays
/// here: a call takes the headers of the moment, and one the server rejects with 401 is started once more with a renewed
/// login. Failures are the exceptions the generated client throws, <see cref="ApiException"/> and <see cref="Problem"/> in
/// Bale's own classes, and .NET's for a request without an answer.
/// </summary>
internal sealed partial class BaleCoreApi : IDisposable
{
    private const string Library = "bale_native";
    private readonly SessionHandle _session;
    private readonly Func<ProfileRequestOption?, string?, CancellationToken, Task<IReadOnlyList<KeyValuePair<string, string>>>> _headers;
    private readonly CancellationTokenSource _lifetime = new();

    /// <param name="server">The server's address without a slash at its end (<see cref="ServerAddress.ToBaseUrl"/>).</param>
    /// <param name="headers">
    /// What a request to the server carries now, as the option's profile or, without one, the acting profile. Given the
    /// bearer a 401 rejected, it renews the login first; without a bearer in its answer the 401 stands.
    /// </param>
    public BaleCoreApi(string server,
        Func<ProfileRequestOption?, string?, CancellationToken, Task<IReadOnlyList<KeyValuePair<string, string>>>> headers)
    {
        _session = Open(server);
        _headers = headers;
    }

    /// <summary>Calls that are all from one profile, or from none.</summary>
    /// <param name="headers">As above.</param>
    public BaleCoreApi(string server, Func<string?, CancellationToken, Task<IReadOnlyList<KeyValuePair<string, string>>>> headers)
        : this(server, (_, rejected, cancellationToken) => headers(rejected, cancellationToken)) { }

    /// <summary>Calls without a login: a 401 is an answer like any other.</summary>
    /// <param name="headers">What every request carries.</param>
    public BaleCoreApi(string server, IReadOnlyList<KeyValuePair<string, string>> headers)
        : this(server, (_, _) => Task.FromResult(headers)) { }

    /// <summary>Runs the call <paramref name="name"/> and reads its result.</summary>
    /// <param name="arguments">Writes the members of the call's argument object.</param>
    /// <param name="profile">Whose call it is, when it is not the acting profile's.</param>
    /// <param name="renewsLogin">False: a 401 is the answer. For a request that nobody but its owner may send again.</param>
    /// <param name="refused">
    /// Makes a result of a refusal's status, for a call whose refusal is an answer like any other. Without it a refusal throws.
    /// </param>
    public async Task<T> CallAsync<T>(string name, JsonTypeInfo<T> resultType, CancellationToken cancellationToken = default,
        Action<Utf8JsonWriter>? arguments = null, ProfileRequestOption? profile = null, bool renewsLogin = true, Func<int, T?>? refused = null) =>
        (await CallForPageAsync(name, resultType, cancellationToken, arguments, profile, renewsLogin, refused).ConfigureAwait(false)).Result;

    /// <summary>Runs the call <paramref name="name"/>, which has no result.</summary>
    /// <param name="arguments">Writes the members of the call's argument object.</param>
    /// <param name="profile">Whose call it is, when it is not the acting profile's.</param>
    public Task RunAsync(string name, CancellationToken cancellationToken, Action<Utf8JsonWriter>? arguments = null,
        ProfileRequestOption? profile = null) =>
        CallAsync(name, BaleCoreApiJson.Default.JsonElement, cancellationToken, arguments, profile);

    /// <summary>Runs the call <paramref name="name"/> and reads its result and the page it made, which the caller disposes.</summary>
    /// <param name="arguments">Writes the members of the call's argument object.</param>
    /// <param name="profile">Whose call it is, when it is not the acting profile's.</param>
    /// <param name="renewsLogin">As for <see cref="CallAsync"/>, like <paramref name="refused"/>.</param>
    /// <returns>Page: null when the call made none.</returns>
    public async Task<(T Result, BaleCorePage? Page)> CallForPageAsync<T>(string name, JsonTypeInfo<T> resultType,
        CancellationToken cancellationToken = default, Action<Utf8JsonWriter>? arguments = null, ProfileRequestOption? profile = null,
        bool renewsLogin = true, Func<int, T?>? refused = null)
    {
        using var ended = Begin(cancellationToken);
        try
        {
            return await CallUntilAnsweredAsync(name, resultType, arguments, profile, renewsLogin, refused, ended.Token).ConfigureAwait(false);
        }
        catch (OperationCanceledException error) when (cancellationToken.IsCancellationRequested && error.CancellationToken != cancellationToken)
        {
            // Callers know their own token (HttpClient does the same).
            throw new TaskCanceledException(error.Message, error, cancellationToken);
        }
    }

    /// <summary>
    /// Runs the call <paramref name="name"/>, which has no result and is on its way when this returns: what Rust does later
    /// comes after it. Rust asks for the login itself (<see cref="AnswerLogins"/>), if the call needs one.
    /// </summary>
    /// <param name="arguments">Writes the members of the call's argument object.</param>
    public async Task RunAtOnceAsync(string name, Action<Utf8JsonWriter>? arguments = null, CancellationToken cancellationToken = default)
    {
        using var ended = Begin(cancellationToken);
        AnswerLogins();
        try
        {
            var (failure, _, _) = await AnswerAsync(name, BaleCoreApiJson.Default.JsonElement, null, arguments, ended.Token).ConfigureAwait(false);
            if (failure is not null) throw Exception(failure, ended.Token);
        }
        catch (OperationCanceledException error) when (cancellationToken.IsCancellationRequested && error.CancellationToken != cancellationToken)
        {
            throw new TaskCanceledException(error.Message, error, cancellationToken);
        }
    }

    /// <summary>What ends a call that starts now.</summary>
    private CancellationTokenSource Begin(CancellationToken cancellationToken)
    {
        ObjectDisposedException.ThrowIf(_lifetime.IsCancellationRequested, this);
        cancellationToken.ThrowIfCancellationRequested();
        return CancellationTokenSource.CreateLinkedTokenSource(cancellationToken, _lifetime.Token);
    }

    private async Task<(T Result, BaleCorePage? Page)> CallUntilAnsweredAsync<T>(string name, JsonTypeInfo<T> resultType,
        Action<Utf8JsonWriter>? arguments, ProfileRequestOption? profile, bool renewsLogin, Func<int, T?>? refused,
        CancellationToken cancellationToken)
    {
        var headers = await _headers(profile, null, cancellationToken).ConfigureAwait(false);
        for (var renewed = false; ; renewed = true)
        {
            var (failure, result, page) = await AnswerAsync(name, resultType, headers, arguments, cancellationToken).ConfigureAwait(false);
            if (failure is null) return (result!, page);
            if (failure.LoginRejected != true || !renewsLogin || renewed || NativeHeaderRefresh.BearerToken(headers) is not { } rejected)
                return (ResultOf(failure), null);
            headers = await _headers(profile, rejected, cancellationToken).ConfigureAwait(false);
            // Signed out while the login was being renewed: the 401 is the answer.
            if (NativeHeaderRefresh.BearerToken(headers) is null) return (ResultOf(failure), null);
        }

        T ResultOf(BaleCoreApiFailure failure) =>
            failure.Error == "refused" && refused is not null ? refused(failure.Status ?? 0)! : throw Exception(failure, cancellationToken);
    }

    /// <summary>Runs the call once. It is on its way when this returns.</summary>
    /// <param name="headers">Null for a call that asks for them itself.</param>
    /// <returns>The failure, or the result and the page.</returns>
    private async Task<(BaleCoreApiFailure? Failure, T? Result, BaleCorePage? Page)> AnswerAsync<T>(string name, JsonTypeInfo<T> resultType,
        IReadOnlyList<KeyValuePair<string, string>>? headers, Action<Utf8JsonWriter>? arguments, CancellationToken cancellationToken)
    {
        using var call = Start(_session, StartJson(name, headers, arguments), out var done);
        try
        {
            await done.WaitAsync(cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            bale_core_api_stop(call);
            throw;
        }
        return Read(call, resultType, out var result) is { } failure ? (failure, default, null)
            : (null, result, BaleCorePage.Own(bale_core_api_page(call)));
    }

    /// <summary>Also ends the calls under way, as disposing an HttpClient does.</summary>
    public void Dispose()
    {
        _lifetime.Cancel();
        _session.Dispose();
    }

    private static byte[] StartJson(string name, IReadOnlyList<KeyValuePair<string, string>>? headers, Action<Utf8JsonWriter>? arguments)
    {
        var buffer = new ArrayBufferWriter<byte>(2048);
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("call", name);
            if (headers is not null)
            {
                json.WritePropertyName("headers");
                NativeHeaderRefresh.Write(json, headers);
            }
            json.WriteStartObject("arguments");
            arguments?.Invoke(json);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }

    internal static Exception Exception(BaleCoreApiFailure failure, CancellationToken cancellationToken) => failure.Error switch
    {
        "stopped" => new OperationCanceledException(cancellationToken),
        "no_answer" => NetworkFailure(failure.Failure ?? 0),
        // A page of some other machine: not a refusal by the server (SiloClient.RejectsRefresh).
        "refused" when failure.Unreadable == true => new JsonException($"The server answered {failure.Status} with something else than a problem document."),
        // An answer without a problem document: nothing to tell but its status.
        "refused" when (failure.Title ?? failure.Detail ?? failure.Type) is null =>
            new ApiException($"The server answered {failure.Status}.") { ResponseStatusCode = failure.Status ?? 0 },
        "refused" => new Problem
        {
            Status = failure.Status, ResponseStatusCode = failure.Status ?? 0,
            Type = failure.Type, Title = failure.Title, Detail = failure.Detail, Reason = failure.Reason,
            Errors = failure.Errors, SessionOver = failure.SessionOver,
        },
        "unreadable" => new JsonException("The server's answer could not be read."),
        "invalid" => new InvalidDataException(failure.Message),
        "journal" when failure.Code is { } code => new IOException("The playback journal could not be read or written.", unchecked((int)0x80070000 | code)),
        "journal" => new IOException("The playback journal could not be read or written."),
        "damaged_journal" => new JsonException("The playback journal could not be read."),
        "impossible" => new InvalidOperationException(failure.Message),
        "position" => new ArgumentOutOfRangeException("position"),
        "other_query" => new InvalidOperationException("The query changed. Reload from the first page."),
        _ => new BaleCoreException(failure.Message ?? failure.Error),
    };

    /// <summary>What .NET's own network code throws for a request that ended without an answer, from http_request.rs's <c>Failure</c>.</summary>
    internal static HttpRequestException NetworkFailure(uint failure)
    {
        var socket = failure switch
        {
            2 => SocketError.TimedOut,
            4 => SocketError.HostNotFound,
            5 => SocketError.ConnectionRefused,
            6 => SocketError.NetworkUnreachable,
            _ => (SocketError?)null,
        };
        var error = failure switch
        {
            2 or 5 or 6 => HttpRequestError.ConnectionError,
            4 => HttpRequestError.NameResolutionError,
            7 => HttpRequestError.SecureConnectionError,
            8 => HttpRequestError.ResponseEnded,
            9 => HttpRequestError.ConfigurationLimitExceeded,
            _ => HttpRequestError.Unknown,
        };
        return new HttpRequestException(error, "The HTTP exchange failed.",
            socket is { } code ? new SocketException((int)code) : failure == 3 ? new TimeoutException() : null);
    }

    private static unsafe SessionHandle Open(string server)
    {
        BaleCoreNative.EnsureLoaded();
        var address = Encoding.UTF8.GetBytes(NativeAddress.OfServer(server));
        fixed (byte* data = address) return new SessionHandle(bale_core_api_open(data, (nuint)address.Length));
    }

    private static unsafe CallHandle Start(SessionHandle session, byte[] json, out Task done)
    {
        var completion = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var context = GCHandle.Alloc(completion);
        nint call;
        int status;
        fixed (byte* data = json) status = bale_core_api_start(session, data, (nuint)json.Length, &Complete, GCHandle.ToIntPtr(context), out call);
        if (status != 0)
        {
            context.Free();
            throw new BaleCoreException("The API call could not start.");
        }
        done = completion.Task;
        return new CallHandle(call);
    }

    /// <returns>The failure, or null with the result in <paramref name="result"/>.</returns>
    private static unsafe BaleCoreApiFailure? Read<T>(CallHandle call, JsonTypeInfo<T> type, out T? result)
    {
        result = default;
        var status = bale_core_api_result(call, out var data, out var length);
        if (status < 0) throw new BaleCoreException("The API call has no result.");
        var json = new ReadOnlySpan<byte>(data, checked((int)length));
        if (status != 0) return JsonSerializer.Deserialize(json, BaleCoreApiJson.Default.BaleCoreApiFailure)!;
        result = JsonSerializer.Deserialize(json, type);
        return null;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static void Complete(nint context)
    {
        var handle = GCHandle.FromIntPtr(context);
        var completion = (TaskCompletionSource)handle.Target!;
        handle.Free();
        completion.TrySetResult();
    }

    private sealed class SessionHandle : SafeHandle
    {
        public SessionHandle(nint value) : base(0, ownsHandle: true) => SetHandle(value);
        public override bool IsInvalid => handle == 0;
        protected override bool ReleaseHandle()
        {
            bale_core_api_close(handle);
            return true;
        }
    }

    private sealed class CallHandle : SafeHandle
    {
        public CallHandle(nint value) : base(0, ownsHandle: true) => SetHandle(value);
        public override bool IsInvalid => handle == 0;
        protected override bool ReleaseHandle()
        {
            bale_core_api_free(handle);
            return true;
        }
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe nint bale_core_api_open(byte* server, nuint length);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_api_close(nint session);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_api_start(SessionHandle session, byte* json, nuint length,
        delegate* unmanaged[Cdecl]<nint, void> done, nint context, out nint call);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_api_stop(CallHandle call);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_api_result(CallHandle call, out byte* json, out nuint length);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern nint bale_core_api_page(CallHandle call);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_api_free(nint call);
}

/// <summary>abi_api.rs's <c>Failed</c>; which members are set depends on <paramref name="Error"/>.</summary>
/// <param name="Failure">http_request.rs's <c>Failure</c>.</param>
/// <param name="Unreadable">A refusal whose problem document can't be read; only of the account's and the player's calls.</param>
/// <param name="Errors">The fields the server found wrong; only of the player's calls.</param>
/// <param name="Code">The system's own code for a journal that can't be read or written.</param>
/// <param name="SessionOver">The refusal ends the play's session: ended.rs's word for how.</param>
internal sealed record BaleCoreApiFailure(string Error, uint? Failure = null, int? Status = null, bool? LoginRejected = null,
    string? Type = null, string? Title = null, string? Detail = null, string? Message = null, bool? Unreadable = null,
    ProblemError[]? Errors = null, string? Reason = null, int? Code = null, string? SessionOver = null);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow, RespectRequiredConstructorParameters = true)]
[JsonSerializable(typeof(BaleCoreApiFailure))]
[JsonSerializable(typeof(ArtworkSettings))]
[JsonSerializable(typeof(KnownSettingsAnswer))]
[JsonSerializable(typeof(LandingAnswer))]
[JsonSerializable(typeof(GridAnswer))]
[JsonSerializable(typeof(ItemDetail))]
[JsonSerializable(typeof(SeasonChoice[]))]
[JsonSerializable(typeof(EpisodeCard[]))]
[JsonSerializable(typeof(CalendarMonthAnswer))]
[JsonSerializable(typeof(ShownRatingSources))]
[JsonSerializable(typeof(string))]
[JsonSerializable(typeof(bool))]
[JsonSerializable(typeof(ServerSetupAnswer))]
[JsonSerializable(typeof(ServerBrandingAnswer))]
[JsonSerializable(typeof(SignInOptions))]
[JsonSerializable(typeof(DeviceLoginCapability))]
[JsonSerializable(typeof(DeviceLoginCode))]
[JsonSerializable(typeof(DeviceLoginPoll))]
[JsonSerializable(typeof(TokenPair))]
[JsonSerializable(typeof(Account))]
[JsonSerializable(typeof(ProfileList))]
[JsonSerializable(typeof(UserLibrary[]))]
[JsonSerializable(typeof(RequestsStatusAnswer))]
[JsonSerializable(typeof(ServerPlaybackCapabilities))]
[JsonSerializable(typeof(PlaybackDecision))]
[JsonSerializable(typeof(PlaybackOffer))]
[JsonSerializable(typeof(PlaybackStartAnswer))]
[JsonSerializable(typeof(PlaybackNewPlan))]
[JsonSerializable(typeof(PlaybackAsked))]
[JsonSerializable(typeof(PlaybackPlanRemembered))]
[JsonSerializable(typeof(int))]
[JsonSerializable(typeof(SessionOver))]
[JsonSerializable(typeof(SpeedTestAnswer))]
[JsonSerializable(typeof(int?))]
internal sealed partial class BaleCoreApiJson : JsonSerializerContext;

/// <summary>The call <c>settings.artwork</c> (artwork_settings.rs).</summary>
/// <param name="TitleArt">Null when it could not be read.</param>
/// <param name="EpisodeImages">"unknown" when it could not be read, else "unsupported", "show" or "hide_unwatched".</param>
internal sealed record ArtworkSettings(bool? TitleArt, string EpisodeImages);

/// <summary>The landing calls (landing_calls.rs). Their rows are in the page that comes with it.</summary>
/// <param name="Digest">Of all the page was built from. The app pages send it back with their next read; C# reads once.</param>
/// <param name="Unchanged">The page of the digest that was sent is still right, and there is no new one.</param>
/// <param name="TitleArt">As in <see cref="ArtworkSettings"/>; only from Home, like <paramref name="EpisodeImages"/>.</param>
internal sealed record LandingAnswer(string Digest, bool Unchanged, bool Incomplete, bool? TitleArt = null, string? EpisodeImages = null);

/// <summary>The calls <c>grid.page</c> and <c>library.collections</c> (grid_calls.rs). Their cards are in the page that comes with it.</summary>
/// <param name="Next">What the next read hands back unchanged; null at the end.</param>
/// <param name="Total">Null when a library doesn't say.</param>
/// <param name="Digest">As in <see cref="LandingAnswer"/>, like <paramref name="Unchanged"/>.</param>
internal sealed record GridAnswer(JsonElement? Next, long? Total, bool TotalExact, string Digest, bool Unchanged);

/// <summary>The call <c>profiles.list</c> (account_calls/profiles.rs).</summary>
/// <param name="MaxProfiles">How many the account can have; null when the server doesn't say.</param>
internal sealed record ProfileList(Profile[] Profiles, long? MaxProfiles);

/// <summary>The call <c>calendar.month</c> (calendar_calls.rs). The releases are in the page that comes with it.</summary>
/// <param name="Releases">How many each day has.</param>
/// <param name="TitleArt">As in <see cref="ArtworkSettings"/>, like <paramref name="EpisodeImages"/>.</param>
internal sealed record CalendarMonthAnswer(int[] Releases, bool? TitleArt, string EpisodeImages);

/// <summary>The call <c>ratings.sources</c> (rating_sources.rs).</summary>
internal sealed record ShownRatingSources(string[] Sources);

/// <summary>The call <c>requests.status</c> (request_calls.rs).</summary>
/// <param name="Summary">The server's own words.</param>
internal sealed record RequestsStatusAnswer(bool Enabled, bool FollowSupported, bool RemoveSupported, string Summary);
