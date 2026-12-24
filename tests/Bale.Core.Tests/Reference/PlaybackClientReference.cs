// The C# original of the player's server calls on the generated client, before they moved to native/bale-core/src/playback_calls.rs
// (docs/rust-port.md, "Page data", step 5e1), for differential tests only. Without what asks the server nothing.
using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Bale.Core.Playback;
using Microsoft.Kiota.Abstractions;
using Microsoft.Kiota.Abstractions.Serialization;
using Microsoft.Kiota.Http.HttpClientLibrary.Middleware.Options;

namespace Bale.Core.Tests.Reference;

internal sealed class PlaybackClientReference
{
    private readonly SiloApiClient _api;
    private readonly IRequestAdapter _adapter;
    private readonly HttpClient _http;
    private readonly Func<PlaybackRequestScope> _captureScope;
    /// <summary>The last start's server-negotiated features (one player plays at a time).</summary>
    private volatile NegotiatedStartFeatures? _negotiated;
    internal Uri Server { get; }

    /// <summary>The profile's buffering-quality mode for this device; SiloClient wires it to its settings feed.</summary>
    internal Func<Settings.BufferingQualityMode> BufferingQualityMode { get; set; } = () => Settings.BufferingQualityModes.Default;

    internal PlaybackClientReference(SiloApiClient api, IRequestAdapter adapter, HttpClient http, Uri server, Func<PlaybackRequestScope> captureScope)
    {
        _api = api;
        _adapter = adapter;
        _http = http;
        Server = server;
        _captureScope = captureScope;
    }

    public Task<PlaybackCapabilities> GetCapabilitiesAsync(CancellationToken cancellationToken = default) =>
        GetCapabilitiesAsync(_captureScope(), cancellationToken);

    internal async Task<PlaybackCapabilities> GetCapabilitiesAsync(PlaybackRequestScope scope, CancellationToken cancellationToken)
    {
        var response = await _api.Api.V2.Playback.Capabilities.GetAsync(config => config.Options.Add(new ActingProfileOption(scope.Request)), cancellationToken)
            .ConfigureAwait(false);
        scope.Request.CheckCurrent();
        return response ?? throw new InvalidDataException("The server returned no playback capabilities.");
    }

    public async Task<Api.Models.PlaybackDecision> StartAsync(PlaybackStartRequestV3 request, IPlaybackInstallationId installation,
        CancellationToken cancellationToken = default)
    {
        var scope = _captureScope();
        if (request.ProfileId != scope.ProfileId) throw new InvalidOperationException("The playback profile changed.");
        var installationId = InstallationId(installation);
        var capabilities = await GetCapabilitiesAsync(scope, cancellationToken).ConfigureAwait(false);
        // repository/SequencedPlayback.kt admits only v3 + sequenced progress; never fall back to v1.
        if (capabilities.Allowed != true || capabilities.State != PlaybackCapabilities_state.Available
            || capabilities.ProtocolVersions?.Contains(PlaybackProtocol.Version) != true
            || capabilities.Features?.Contains(PlaybackProtocol.SequencedProgressFeature) != true)
            throw new InvalidOperationException("Sequenced video playback is unavailable for this profile.");
        if (capabilities.InstallationId != installationId)
            throw new InvalidOperationException("The playback installation does not match the server capabilities.");

        // Speed test (connection_speed_v1): a start on an unmetered link declares buffering_quality_v1 and
        // sends the highest current reading as a probe estimate. Without one the server fills in its reading.
        var features = PlaybackProtocol.NegotiatedStartFeatures(request, capabilities.Features);
        int? estimate = null;
        if (Speed.EstimatesEnabled && ConnectionSpeed.Offered(capabilities.Features) && !Speed.Metered)
        {
            if (!features.Contains(ConnectionSpeed.BufferingQualityFeature)) features = features.Append(ConnectionSpeed.BufferingQualityFeature).ToArray();
            Speed.Update(Schedule(capabilities), null);
            if (!Speed.IgnoreLimits) estimate = Speed.StartEstimate(DateTimeOffset.UtcNow);
        }
        // Replans of this attempt repeat what the start negotiated (ApplePlaybackV3PlanAdapter/PlaybackSessionBridge).
        _negotiated = new(request.PlaybackAttemptId, features.Except(request.ClientFeatures, StringComparer.Ordinal).ToArray())
        {
            BandwidthEstimateKbps = estimate,
        };
        return await PostAsync("/api/v2/playback/start", request with
            {
                InstallationId = installationId,
                ClientFeatures = features,
                BandwidthEstimateKbps = estimate,
                BandwidthEstimateSource = estimate is null ? null : ConnectionSpeed.ProbeSource,
                LearnedLimit = PlaybackProtocol.LearnedLimit(features, BufferingQualityMode(), IgnoredLimit(request.LearnedLimit)),
                ClientPlaybackContext = request.ClientPlaybackContext.WithoutInactiveClientTransformations(),
            },
            PlaybackJson.Default.PlaybackStartRequestV3, scope, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>The attempt's start negotiated <paramref name="feature"/> with the server (buffering_quality_v1, subrip_sidecar_v1).</summary>
    public bool Negotiated(string playbackAttemptId, string feature) =>
        _negotiated is { } negotiated && negotiated.PlaybackAttemptId == playbackAttemptId && negotiated.Added.Contains(feature);

    /// <summary>The speed-test estimate the attempt's start sent, or null.</summary>
    public int? StartEstimateKbps(string playbackAttemptId) =>
        _negotiated is { } negotiated && negotiated.PlaybackAttemptId == playbackAttemptId ? negotiated.BandwidthEstimateKbps : null;

    public Task<Api.Models.PlaybackDecision> ReplanAsync(string sessionId, PlaybackReplanRequestV3 request, IPlaybackInstallationId installation,
        CancellationToken cancellationToken = default)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(sessionId);
        var features = PlaybackProtocol.ReplanFeatures(request, _negotiated);
        if (Speed.IgnoreLimits) request = request with { BandwidthEstimateKbps = null };
        return PostAsync($"/api/v2/playback/{Uri.EscapeDataString(sessionId)}/replan",
            PlaybackProtocol.BufferingQualityFields(request, features) with
            {
                InstallationId = InstallationId(installation),
                ClientFeatures = features,
                LearnedLimit = PlaybackProtocol.LearnedLimit(features, BufferingQualityMode(), IgnoredLimit(request.LearnedLimit)),
                ClientPlaybackContext = request.ClientPlaybackContext.WithoutInactiveClientTransformations(),
            }, PlaybackJson.Default.PlaybackReplanRequestV3,
            _captureScope(), cancellationToken);
    }

    private string? IgnoredLimit(string? requested) => Speed.IgnoreLimits ? PlaybackProtocol.LearnedLimitIgnore : requested;

    private async Task<Api.Models.PlaybackDecision> PostAsync<T>(string path, T body, JsonTypeInfo<T> type,
        PlaybackRequestScope scope, CancellationToken cancellationToken)
    {
        // Kiota loses DeliveryCapabilityV3 inside the deliveries dictionary (AdditionalData only).
        // Keep the fallback body typed and AOT-safe, but retain the existing authenticated HttpClient.
        using var stream = new MemoryStream(JsonSerializer.SerializeToUtf8Bytes(body, type));
        var request = new RequestInformation(Method.POST, "{+baseurl}" + path,
            new Dictionary<string, object> { ["baseurl"] = _adapter.BaseUrl! });
        request.Headers.TryAdd("Accept", "application/json");
        request.SetStreamContent(stream, "application/json");
        request.AddRequestOptions(new IRequestOption[] { new ActingProfileOption(scope.Request), new RetryHandlerOption { MaxRetry = 0 }, new SingleAttemptRequestOption() });
        var response = await _adapter.SendAsync(request, Api.Models.PlaybackDecision.CreateFromDiscriminatorValue, ProblemErrors,
            cancellationToken).ConfigureAwait(false);
        scope.Request.CheckCurrent();
        return response ?? throw new InvalidDataException("The server returned no playback decision.");
    }

    /// <summary>Every error answer as a v2 problem, so its type stays readable.</summary>
    private static readonly Dictionary<string, ParsableFactory<IParsable>> ProblemErrors = new()
    {
        ["4XX"] = Api.Models.Problem.CreateFromDiscriminatorValue,
        ["5XX"] = Api.Models.Problem.CreateFromDiscriminatorValue,
    };

    internal async Task<Api.Models.PlaybackMutation> ProgressAsync(string sessionId, PlaybackProgressV2 progress, PlaybackRequestScope scope,
        CancellationToken cancellationToken)
    {
        // The generated builder maps only the contract's listed codes, and the contract lists no 410 for progress, so a
        // server end (PlaybackServerEnds) would arrive without its problem type. Send its own request with every error
        // read as a problem instead, as start and replan do.
        var request = _api.Api.V2.Playback[sessionId].Progress.ToPostRequestInformation(new PlaybackProgressBody
        {
            InstallationId = progress.InstallationId, Sequence = progress.Sequence,
            Position = progress.Position, IsPaused = progress.IsPaused,
        }, config =>
        {
            config.Options.Add(new ActingProfileOption(scope.Request));
            config.Options.Add(new RetryHandlerOption { MaxRetry = 0 });
        });
        var response = await _adapter.SendAsync(request, Api.Models.PlaybackMutation.CreateFromDiscriminatorValue, ProblemErrors,
            cancellationToken).ConfigureAwait(false);
        scope.Request.CheckCurrent();
        return response ?? throw new InvalidDataException("The server returned no playback progress receipt.");
    }

    internal async Task<Api.Models.PlaybackMutation> StopAsync(string sessionId, PlaybackStopV2 stop, PlaybackRequestScope scope,
        CancellationToken cancellationToken)
    {
        var response = await _api.Api.V2.Playback[sessionId].DeleteAsync(new PlaybackStopBody
        {
            InstallationId = stop.InstallationId, StopId = stop.StopId, Sequence = stop.Sequence,
            Position = stop.Position, IsPaused = stop.IsPaused,
        }, config =>
        {
            config.Options.Add(new ActingProfileOption(scope.Request));
            config.Options.Add(new RetryHandlerOption { MaxRetry = 0 });
            config.Options.Add(new SingleAttemptRequestOption());
        }, cancellationToken).ConfigureAwait(false);
        scope.Request.CheckCurrent();
        return response ?? throw new InvalidDataException("The server returned no playback stop receipt.");
    }

    internal static string InstallationId(IPlaybackInstallationId installation)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(installation.InstallationId);
        return installation.InstallationId;
    }

    /// <summary>The speed-test state for this server; the platform drives tests, starts read the estimate.</summary>
    public ConnectionSpeedState Speed { get; } = new();

    /// <summary>
    /// The capability response's schedule, or null without connection_speed_v1. The probe must be on this
    /// server's origin: the authenticated client never sends credentials to another host.
    /// </summary>
    public ConnectionSpeedSchedule? Schedule(PlaybackCapabilities capabilities)
    {
        if (!ConnectionSpeed.Offered(capabilities.Features) || string.IsNullOrWhiteSpace(capabilities.BandwidthProbeUrl)) return null;
        if (!Uri.TryCreate(Server, capabilities.BandwidthProbeUrl, out var probe)
            || !string.Equals(probe.Scheme, Server.Scheme, StringComparison.OrdinalIgnoreCase)
            || !string.Equals(probe.Host, Server.Host, StringComparison.OrdinalIgnoreCase) || probe.Port != Server.Port)
            return null;
        var maxAge = capabilities.BandwidthProbeMaxAgeSeconds is long seconds and > 0 ? TimeSpan.FromSeconds(seconds) : TimeSpan.FromDays(7);
        int? target = capabilities.BandwidthProbeTargetKbps is long t and > 0 ? (int)Math.Min(t, ConnectionSpeedMeter.MaxKbps) : null;
        return new(probe, target, capabilities.BandwidthProbeAutomatic ?? true, maxAge);
    }

    /// <summary>Reads capabilities and the connection state, keeping both in <see cref="Speed"/>.</summary>
    public async Task<ConnectionStateV2?> RefreshConnectionAsync(CancellationToken cancellationToken = default)
    {
        var scope = _captureScope();
        var capabilities = await GetCapabilitiesAsync(scope, cancellationToken).ConfigureAwait(false);
        var schedule = Schedule(capabilities);
        if (schedule is null)
        {
            Speed.Update(null, null);
            return null;
        }
        using var request = Request(HttpMethod.Get, new Uri(Server, "/api/v2/playback/connection"), scope);
        using var response = await _http.SendAsync(request, cancellationToken).ConfigureAwait(false);
        scope.Request.CheckCurrent();
        if (!response.IsSuccessStatusCode)
        {
            Speed.Update(schedule, null);
            return null;
        }
        var body = await response.Content.ReadAsStreamAsync(cancellationToken).ConfigureAwait(false);
        var state = await JsonSerializer.DeserializeAsync(body, ConnectionSpeedJson.Default.ConnectionStateV2, cancellationToken)
            .ConfigureAwait(false);
        Speed.Update(schedule, state);
        return state;
    }

    /// <summary>
    /// Runs one speed test against the schedule's probe on one connection. The clock starts at the first
    /// body byte; a missing first byte after 10 s, a dropped connection or a short body measures nothing.
    /// </summary>
    public async Task<ConnectionSpeedTestOutcome> RunSpeedTestAsync(ConnectionSpeedSchedule schedule, ConnectionSpeedTestMode mode,
        CancellationToken cancellationToken)
    {
        var scope = _captureScope();
        var meter = new ConnectionSpeedMeter(mode, mode == ConnectionSpeedTestMode.Quick ? schedule.TargetKbps : null);
        using var request = Request(HttpMethod.Get, WithSize(schedule.ProbeUrl, meter.RequestedBytes), scope);
        request.Headers.CacheControl = new() { NoCache = true, NoStore = true };
        request.Headers.AcceptEncoding.ParseAdd("identity");
        // A 429 holds the next test; the retry handler would wait and repeat this one.
        request.Options.Set(new HttpRequestOptionsKey<RetryHandlerOption>(typeof(RetryHandlerOption).FullName!),
            new RetryHandlerOption { MaxRetry = 0 });
        // Only the probe itself measures the way to the server.
        request.Options.Set(DotNetTransport.KeepsRedirects, true);
        using var firstByte = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        firstByte.CancelAfter(ConnectionSpeedMeter.FirstByteTimeout);
        try
        {
            using var response = await _http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, firstByte.Token).ConfigureAwait(false);
            if (response.StatusCode == HttpStatusCode.TooManyRequests)
            {
                var retry = response.Headers.RetryAfter is { } header
                    ? header.Delta ?? (header.Date is { } date ? date - DateTimeOffset.UtcNow : (TimeSpan?)null) : null;
                return new(null, retry is { } wait ? (wait < TimeSpan.FromSeconds(1) ? TimeSpan.FromSeconds(1) : wait) : ConnectionSpeed.DefaultRetryAfter);
            }
            if (!response.IsSuccessStatusCode) return new(null);
            await using var body = await response.Content.ReadAsStreamAsync(firstByte.Token).ConfigureAwait(false);
            return await MeasureAsync(body, response.Content.Headers.ContentLength, meter, firstByte.Token, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception ex) when (ex is HttpRequestException or IOException or JsonException
            or OperationCanceledException && !cancellationToken.IsCancellationRequested)
        {
            return new(null);
        }
    }

    private static async Task<ConnectionSpeedTestOutcome> MeasureAsync(Stream body, long? expected, ConnectionSpeedMeter meter,
        CancellationToken firstByte, CancellationToken cancellationToken)
    {
        var buffer = new byte[64 * 1024];
        var read = await body.ReadAsync(buffer, firstByte).ConfigureAwait(false);
        if (read == 0) return new(null);
        var clock = Stopwatch.StartNew();
        long received = read;
        meter.Add(0, read);
        // The limit closes silent windows too: a stalled transfer stops on the client's clock.
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        limit.CancelAfter(TimeSpan.FromMilliseconds(meter.LimitMs));
        while (true)
        {
            int count;
            try { count = await body.ReadAsync(buffer, limit.Token).ConfigureAwait(false); }
            catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested)
            {
                return new(meter.Result(meter.StopAt(meter.LimitMs) ?? meter.LimitMs)) { WindowKbps = meter.WindowKbps };
            }
            var now = clock.ElapsedMilliseconds;
            if (count == 0)
            {
                // A clean end; a body short of its Content-Length is a failed transfer.
                if (expected is { } length && received < length) return new(null);
                return new(meter.Result(meter.StopAt(now) ?? now, now)) { WindowKbps = meter.WindowKbps };
            }
            if (meter.StopAt(now) is { } stop && stop <= now) return new(meter.Result(stop)) { WindowKbps = meter.WindowKbps };
            meter.Add(now, count);
            received += count;
        }
    }

    /// <summary>Reports a result. A manual Test speed result clears the server's playback sample.</summary>
    public async Task<ConnectionSpeedReport> ReportSpeedTestAsync(ConnectionProbeReportV2 report, CancellationToken cancellationToken)
    {
        var scope = _captureScope();
        try
        {
            using var request = Request(HttpMethod.Post, new Uri(Server, "/api/v2/playback/bandwidth-probe/results"), scope);
            request.Content = new ByteArrayContent(JsonSerializer.SerializeToUtf8Bytes(report, ConnectionSpeedJson.Default.ConnectionProbeReportV2));
            request.Content.Headers.ContentType = new("application/json");
            using var response = await _http.SendAsync(request, cancellationToken).ConfigureAwait(false);
            scope.Request.CheckCurrent();
            if (response.IsSuccessStatusCode) return ConnectionSpeedReport.Accepted;
            return (int)response.StatusCode >= 500 ? ConnectionSpeedReport.TransportFailure : ConnectionSpeedReport.Refused;
        }
        catch (Exception ex) when (ex is HttpRequestException or IOException or OperationCanceledException && !cancellationToken.IsCancellationRequested)
        {
            return ConnectionSpeedReport.TransportFailure;
        }
    }

    /// <summary>DELETE /api/v2/playback/connection/learned-limit (Settings → Reset).</summary>
    public async Task<bool> ResetLearnedLimitAsync(CancellationToken cancellationToken)
    {
        var scope = _captureScope();
        using var request = Request(HttpMethod.Delete, new Uri(Server, "/api/v2/playback/connection/learned-limit"), scope);
        using var response = await _http.SendAsync(request, cancellationToken).ConfigureAwait(false);
        scope.Request.CheckCurrent();
        if (response.IsSuccessStatusCode) Speed.ForgetLearnedLimit();
        return response.IsSuccessStatusCode;
    }

    private static HttpRequestMessage Request(HttpMethod method, Uri uri, PlaybackRequestScope scope)
    {
        var request = new HttpRequestMessage(method, uri);
        request.Headers.Accept.ParseAdd("application/json");
        ActingProfileOption.Set(request, scope.Request);
        return request;
    }

    private static Uri WithSize(Uri probe, long size)
    {
        var builder = new UriBuilder(probe);
        var query = builder.Query.TrimStart('?');
        var parts = query.Split('&', StringSplitOptions.RemoveEmptyEntries).Where(part => !part.StartsWith("size=", StringComparison.Ordinal));
        builder.Query = string.Join('&', parts.Append("size=" + size.ToString(CultureInfo.InvariantCulture)));
        return builder.Uri;
    }

    /// <summary>
    /// The playing file's effective markers (<c>GET /api/v2/markers/files/{file_id}</c>, getFileMarkers): every occurrence
    /// from <c>marker_segments</c>. The catalog detail Bale starts from carries only the first occurrence of each kind, and
    /// the server fills on-demand online markers only for a read that names the file, as the TV apps' watch read does
    /// (TvPlayerViewModel.kt reconcileMarkers; silo-server playback_lazy_markers.go, watch_state_service.go).
    /// </summary>
    public async Task<MarkerTimeline> FileMarkersAsync(string fileId, CancellationToken cancellationToken = default)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(fileId);
        var scope = _captureScope();
        var markers = await _api.Api.V2.Markers.Files[fileId].GetAsync(config => config.Options.Add(new ActingProfileOption(scope.Request)), cancellationToken)
            .ConfigureAwait(false);
        scope.Request.CheckCurrent();
        return markers is null ? throw new InvalidDataException("The server returned no markers.") : Timeline(markers);
    }

    /// <summary>
    /// The file's effective markers (getFileMarkers): every occurrence from <c>marker_segments</c>; the singular fields
    /// stand in only when a server leaves the list out.
    /// </summary>
    private static MarkerTimeline Timeline(FileMarkers markers)
    {
        var segments = markers.MarkerSegments?
            .Where(segment => segment.Kind is not null && segment.StartSeconds is not null && segment.EndSeconds is not null)
            .Select(segment => (Kind(segment.Kind!.Value), segment.StartSeconds!.Value, segment.EndSeconds!.Value))
            .ToList();
        return MarkerTimeline.Resolve(segments, Range(markers.Intro), Range(markers.Credits), Range(markers.Recap), Range(markers.Preview));
    }

    private static MarkerRange? Range(MarkerSegment? segment) =>
        segment is { StartSeconds: { } start, EndSeconds: { } end } ? new MarkerRange(start, end) : null;

    private static MarkerKind Kind(MarkerOccurrence_kind kind) => kind switch
    {
        MarkerOccurrence_kind.Intro => MarkerKind.Intro,
        MarkerOccurrence_kind.Credits => MarkerKind.Credits,
        MarkerOccurrence_kind.Recap => MarkerKind.Recap,
        _ => MarkerKind.Preview,
    };

    /// <summary>
    /// Posts one route event. Best effort: a failure is reported, never thrown for network or HTTP errors, and nothing
    /// retries (a later send would have to omit throughput_kbps, which the server files under the sender's connection).
    /// </summary>
    public async Task<bool> ReportRouteEventAsync(PlaybackRouteEventV2 routeEvent, CancellationToken cancellationToken = default)
    {
        var scope = _captureScope();
        try
        {
            using var request = Request(HttpMethod.Post, new Uri(Server, "/api/v2/playback/route-events"), scope);
            // A 429 means drop (PlaybackRouteEventBody): never let the retry handler resend it.
            request.Options.Set(new HttpRequestOptionsKey<RetryHandlerOption>(typeof(RetryHandlerOption).FullName!),
                new RetryHandlerOption { MaxRetry = 0 });
            request.Content = new ByteArrayContent(PlaybackRouteEvents.Serialize(routeEvent));
            request.Content.Headers.ContentType = new("application/json");
            using var response = await _http.SendAsync(request, cancellationToken).ConfigureAwait(false);
            scope.Request.CheckCurrent();
            return response.IsSuccessStatusCode;
        }
        catch (Exception ex) when (ex is HttpRequestException or IOException or OperationCanceledException && !cancellationToken.IsCancellationRequested)
        {
            return false;
        }
    }
}
