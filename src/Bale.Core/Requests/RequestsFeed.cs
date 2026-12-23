using System.Net.Sockets;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Requests;

public sealed record RequestsCapability(bool Enabled = false, bool Resolved = false, bool FollowSupported = false, bool RemoveFailedSupported = false);
public sealed record RequestMutationResult(bool Succeeded, string? Message = null, bool Unconfirmed = false);

/// <summary>
/// The viewer's requests: what the server lets them do, the Requests page, a title's page, and the changes they make. Rust
/// reads, sends each press once and remembers (native/bale-core/src/request_calls.rs); here is who is looking, and what a
/// change that went wrong says. Failed reads are the generated client's exceptions, and an <see cref="InvalidDataException"/>
/// for an answer that misses something.
/// </summary>
public sealed class RequestsFeed
{
    private readonly BaleCoreApi _native;
    private readonly Lock _gate = new();

    /// <summary>Counts the viewers. Every call carries its own, and Rust forgets what it knows of a viewer when the next one's first call comes.</summary>
    private long _viewer;
    private RequestsCapability _capability = new();
    private Exception? _lastProbeError;
    private string? _lastProbeSummary;

    internal RequestsFeed(BaleCoreApi native) => _native = native;

    public RequestsCapability Capability { get { lock (_gate) return _capability; } }
    public Exception? LastProbeError { get { lock (_gate) return _lastProbeError; } }

    /// <summary>The server's own words about the feature; null after a failed probe.</summary>
    public string? LastProbeSummary { get { lock (_gate) return _lastProbeSummary; } }

    /// <summary>Another account or profile is about to act: call it before the first request that is theirs.</summary>
    public void Reset()
    {
        lock (_gate)
        {
            _viewer++;
            _capability = new();
            _lastProbeError = null;
            _lastProbeSummary = null;
        }
    }

    /// <summary>RequestsFeatureStore.kt: hidden at the start; a failed probe keeps the last answer.</summary>
    public async Task<RequestsCapability> RefreshCapabilityAsync(CancellationToken cancellationToken = default)
    {
        var viewer = Viewer();
        RequestsStatusAnswer? status = null;
        Exception? failure = null;
        try
        {
            status = await _native.CallAsync("requests.status", BaleCoreApiJson.Default.RequestsStatusAnswer, cancellationToken,
                Arguments(viewer)).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
        catch (Exception ex) { failure = ex; }
        lock (_gate)
        {
            CheckViewer(viewer);
            _capability = status is null ? _capability with { Resolved = true }
                : new(status.Enabled, true, status.FollowSupported, status.RemoveSupported);
            _lastProbeError = failure;
            _lastProbeSummary = status?.Summary;
            return _capability;
        }
    }

    /// <summary>The Requests page's rows, the viewer's own requests read anew. Whoever asked disposes them.</summary>
    public async Task<RequestRows> LoadAsync(CancellationToken cancellationToken = default) =>
        new(await ReadAsync("requests.list", cancellationToken).ConfigureAwait(false));

    /// <summary>A title that can be requested. Whoever asked disposes it.</summary>
    /// <param name="forceMine">Reads the viewer's own requests also when the last read still counts. The title does without them when they can't be read.</param>
    public async Task<RequestDetail> LoadDetailAsync(string mediaType, long tmdbId, bool forceMine = false,
        CancellationToken cancellationToken = default)
    {
        var page = await ReadAsync("requests.title", cancellationToken, json =>
        {
            json.WriteString("type", mediaType);
            json.WriteNumber("id", tmdbId);
            json.WriteBoolean("force", forceMine);
        }).ConfigureAwait(false);
        return new(page, mediaType, tmdbId);
    }

    /// <summary>RequestDetailViewModel.kt: the explicit Request button is the confirmation (one tap).</summary>
    public Task<RequestMutationResult> CreateAsync(NewRequest title, CancellationToken cancellationToken = default) =>
        ChangeAsync("requests.create", json =>
        {
            json.WritePropertyName("title");
            title.Title.WriteTo(json);
        }, null, RequestPresentation.UnconfirmedSubmit, "Failed to submit request", cancellationToken);

    /// <summary>TvRequestDetailScreen.kt cancels on the explicit pill; the list's long-press dialog starts on Close.</summary>
    /// <param name="request">Its id.</param>
    public Task<RequestMutationResult> CancelAsync(string request, CancellationToken cancellationToken = default) =>
        ChangeAsync("requests.cancel", json => json.WriteString("id", request), null,
            RequestPresentation.UnconfirmedCancel, "Couldn't cancel the request", cancellationToken);

    /// <summary>
    /// Takes a failed request off the server's list. <see cref="RequestMutationResult.Succeeded"/> is true when it is gone,
    /// silently when another device had removed it.
    /// </summary>
    /// <param name="request">Its id.</param>
    public Task<RequestMutationResult> RemoveFailedAsync(string request, CancellationToken cancellationToken = default) =>
        ChangeAsync("requests.remove", json => json.WriteString("id", request), RequestPresentation.Removed,
            RequestPresentation.UnconfirmedRemove, "Couldn't remove the request", cancellationToken);

    /// <summary>Tells the viewer when someone else's request arrives, or ends that. <paramref name="title"/> then stands as the server says.</summary>
    public async Task<RequestMutationResult> FollowAsync(RequestDetail title, bool on, CancellationToken cancellationToken = default)
    {
        var viewer = Viewer();
        try
        {
            var answer = await _native.CallAsync("requests.follow", BaleCoreApiJson.Default.FollowAnswer, cancellationToken,
                Arguments(viewer, json =>
                {
                    json.WriteString("type", title.MediaType);
                    json.WriteNumber("id", title.TmdbId);
                    json.WriteBoolean("on", on);
                })).ConfigureAwait(false);
            if (answer.Outcome != "done") return new(false);
            lock (_gate) CheckViewer(viewer);
            title.Follow(answer.Request);
            return new(true, on ? "We'll let you know when it's available" : "Notification turned off");
        }
        catch (Exception ex) { return new(false, ErrorMessage(ex, "Failed to update notification")); }
    }

#if DEBUG_SERVER
    /// <summary>The list with built-in requests and titles, read from no server.</summary>
    public async Task<RequestRows> SampleAsync() =>
        new((await _native.CallForPageAsync("requests.sample", BaleCoreApiJson.Default.JsonElement).ConfigureAwait(false)).Page!);
#endif

    private async Task<BaleCorePage> ReadAsync(string call, CancellationToken cancellationToken, Action<Utf8JsonWriter>? arguments = null)
    {
        var viewer = Viewer();
        var (_, page) = await _native.CallForPageAsync(call, BaleCoreApiJson.Default.JsonElement, cancellationToken,
            Arguments(viewer, arguments)).ConfigureAwait(false);
        if (viewer == Viewer()) return page!;
        page!.Dispose();
        throw ViewerChanged();
    }

    /// <summary>Sends a change, which Rust does once at most. It holds the button of one that may have reached the server.</summary>
    /// <param name="done">What a change that was made says.</param>
    /// <param name="failed">What one says that the server refused without a word.</param>
    private async Task<RequestMutationResult> ChangeAsync(string call, Action<Utf8JsonWriter> arguments, string? done,
        string unconfirmed, string failed, CancellationToken cancellationToken)
    {
        try
        {
            return await _native.CallAsync(call, BaleCoreApiJson.Default.String, cancellationToken,
                Arguments(Viewer(), arguments)).ConfigureAwait(false) switch
            {
                "done" => new(true, done),
                "gone" => new(true),
                "changed" => new(false, RequestPresentation.RemoveConflict),
                "unconfirmed" => new(false, unconfirmed, true),
                _ => new(false),
            };
        }
        catch (Exception ex)
        {
            var uncertain = IsUncertain(ex);
            return new(false, uncertain ? unconfirmed : ErrorMessage(ex, failed), uncertain);
        }
    }

    /// <summary>
    /// Written once the call has its login, and again when a refused one was renewed: a login of the next viewer never goes
    /// out with a call of this one.
    /// </summary>
    private Action<Utf8JsonWriter> Arguments(long viewer, Action<Utf8JsonWriter>? more = null) => json =>
    {
        lock (_gate) CheckViewer(viewer);
        json.WriteNumber("viewer", viewer);
        more?.Invoke(json);
    };

    private long Viewer() { lock (_gate) return _viewer; }

    private void CheckViewer(long viewer)
    {
        if (viewer != _viewer) throw ViewerChanged();
    }

    private static OperationCanceledException ViewerChanged() => new("The acting account or profile changed.");

    public static bool IsUncertain(Exception error)
    {
        // RequestMutations.kt: no usable answer may mean the server acted. Never automatically resend.
        if (error is ApiException apiError)
            return apiError.ResponseStatusCode is 502 or 503 or 504 && (error is not Problem problem || string.IsNullOrEmpty(problem.Type));
        for (Exception? cause = error; cause is not null; cause = cause.InnerException)
        {
            if (cause is SocketException { SocketErrorCode: SocketError.HostNotFound or SocketError.ConnectionRefused or SocketError.NetworkUnreachable or SocketError.HostUnreachable })
                return false;
        }
        return true;
    }

    public static string ErrorMessage(Exception error, string fallback = "Failed to load requests")
    {
        if (error is Problem problem)
        {
            var code = problem.Type?.Split('/', ':').LastOrDefault();
            if (code == "validation_failed") return "That request couldn't be submitted";
            if (code is "capability_disabled" or "capability_not_configured" or "capability_unsupported") return "Requests are turned off";
            if (!string.IsNullOrWhiteSpace(problem.Detail)) return problem.Detail;
        }
        for (Exception? cause = error; cause is not null; cause = cause.InnerException)
            if (cause is TimeoutException or OperationCanceledException) return "The server took too long to respond. Try again.";
        return error is HttpRequestException ? "Network error. Check your connection." : fallback;
    }
}
