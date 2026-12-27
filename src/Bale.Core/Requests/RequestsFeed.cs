using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Requests;

public sealed record RequestsCapability(bool Enabled = false, bool Resolved = false, bool FollowSupported = false, bool RemoveFailedSupported = false);

/// <summary>
/// What the server lets the viewer request, and who is looking. The pages themselves, what they read and what they send are
/// Rust's (<see cref="SiloClient.CreateRequestsPage"/>, <see cref="SiloClient.CreateRequestTitlePage"/>;
/// native/bale-core/src/request_calls.rs).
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
        var viewer = Viewer;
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

    /// <summary>
    /// Written once the call has its login, and again when a refused one was renewed: a login of the next viewer never goes
    /// out with a call of this one.
    /// </summary>
    private Action<Utf8JsonWriter> Arguments(long viewer) => json =>
    {
        lock (_gate) CheckViewer(viewer);
        json.WriteNumber("viewer", viewer);
    };

    /// <summary>Who is looking: a page in Rust makes its calls in this viewer's name.</summary>
    internal long Viewer { get { lock (_gate) return _viewer; } }

    private void CheckViewer(long viewer)
    {
        if (viewer != _viewer) throw new OperationCanceledException("The acting account or profile changed.");
    }
}
