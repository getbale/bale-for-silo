using System.Buffers;
using System.Text.Json;
using Bale.Core.Api;
using Bale.Core.Connection;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// Stable playback installation identity, persisted by the platform. It must match installation_id
/// from /playback/capabilities, not a newly generated device ID (network/apiv2/PlaybackV2Api.kt).
/// </summary>
public interface IPlaybackInstallationId
{
    string InstallationId { get; }
}

internal sealed record PlaybackRequestScope(string? AccountId, string ProfileId, ProfileRequestOption Request);

/// <summary>
/// Solo v2 video exchanges, following shared/src/commonMain/kotlin/org/siloserver/silo/network/apiv2/PlaybackV2Api.kt.
/// What a start or a replan asks for is decided here; the requests run in Rust (native/bale-core/src/playback_calls.rs). Each one is
/// sent as the profile whose play it is, and its answer counts only while that profile is still the acting one.
/// </summary>
public sealed partial class PlaybackClient
{
    private readonly BaleCoreApi _native;
    private readonly SiloApiClient _api;
    private readonly HttpClient _http;
    private readonly Func<PlaybackRequestScope> _captureScope;
    private readonly PlaybackMedia.HeaderCapture? _captureHeaders;
    /// <summary>The last start's server-negotiated features (one player plays at a time).</summary>
    private volatile NegotiatedStartFeatures? _negotiated;
    internal Uri Server { get; }

    /// <summary>For the age of a head start's answer and <see cref="LastStart"/>.</summary>
    internal TimeProvider Time { get; init; } = TimeProvider.System;

    /// <summary>How long the server took for the last start it decided on (one player plays at a time).</summary>
    public PlaybackStartTimes? LastStart { get; private set; }

    /// <summary>The profile's buffering-quality mode for this device; SiloClient wires it to its settings feed.</summary>
    internal Func<Settings.BufferingQualityMode> BufferingQualityMode { get; set; } = () => Settings.BufferingQualityModes.Default;

    internal PlaybackClient(BaleCoreApi native, SiloApiClient api, HttpClient http, Uri server, Func<PlaybackRequestScope> captureScope,
        PlaybackMedia.HeaderCapture? captureHeaders = null)
    {
        _native = native;
        _api = api;
        _http = http;
        Server = server;
        _captureScope = captureScope;
        _captureHeaders = captureHeaders;
    }

    /// <summary>Capture this plan's credential owner once; later reads must never adopt another viewer.</summary>
    public PlaybackMedia OpenMedia(PlaybackPlan plan)
    {
        var scope = _captureScope();
        var uri = PlaybackMediaUrl.Resolve(plan.Stream?.Url, Server)
            ?? throw new InvalidDataException("The playback plan has no playable stream.");
        return new(_http, Server, scope, plan, uri, _captureHeaders);
    }

    /// <summary>The sidecar Bale's overlay should draw for this plan, or null (off, burned in, unusable).</summary>
    public PlaybackSubtitleSource? ResolveSubtitles(PlaybackPlan plan) => PlaybackSubtitleResolver.Resolve(plan, Server);

    public PlaybackSubtitleSource? ResolveEmbeddedPgs(PlaybackPlan plan) => PlaybackSubtitleResolver.ResolveEmbeddedPgs(plan, Server);

    /// <summary>The in-container image track Bale's overlay should draw for this plan, or null.</summary>
    public PlaybackEmbeddedSubtitle? ResolveEmbeddedSubtitles(PlaybackPlan plan) => PlaybackSubtitleResolver.ResolveEmbedded(plan);

    public Task<ServerPlaybackCapabilities> GetCapabilitiesAsync(CancellationToken cancellationToken = default) =>
        GetCapabilitiesAsync(_captureScope(), cancellationToken);

    internal async Task<ServerPlaybackCapabilities> GetCapabilitiesAsync(PlaybackRequestScope scope, CancellationToken cancellationToken)
    {
        var response = await _native.CallAsync("playback.capabilities", BaleCoreApiJson.Default.ServerPlaybackCapabilities, cancellationToken,
            profile: scope.Request).ConfigureAwait(false);
        scope.Request.CheckCurrent();
        return response ?? throw new InvalidDataException("The server returned no playback capabilities.");
    }

    /// <summary>
    /// Sends the first request of a start now, before the player knows the rest of it. <see cref="StartAsync(PlaybackStartRequestV3,
    /// IPlaybackInstallationId, PlaybackHeadStart?, CancellationToken)"/> takes what comes of it. Never fails.
    /// </summary>
    /// <param name="calledOff">Ends the request when the start won't happen.</param>
    public PlaybackHeadStart BeginStart(CancellationToken calledOff)
    {
        PlaybackRequestScope? scope = null;
        try { scope = _captureScope(); }
        catch (InvalidOperationException) { /* Nobody is signed in: the start itself says so. */ }
        return new(this, scope, calledOff);
    }

    /// <summary>What the server offers: <paramref name="headStart"/>'s answer, or asked for now when that doesn't count.</summary>
    public async Task<ServerPlaybackCapabilities> GetCapabilitiesAsync(PlaybackHeadStart? headStart, CancellationToken cancellationToken = default) =>
        (await GetCapabilitiesAsync(headStart, _captureScope(), cancellationToken).ConfigureAwait(false)).Capabilities;

    /// <returns>Took: how long the server took for the answer.</returns>
    private async Task<(ServerPlaybackCapabilities Capabilities, bool Early, TimeSpan Took)> GetCapabilitiesAsync(PlaybackHeadStart? headStart,
        PlaybackRequestScope scope, CancellationToken cancellationToken)
    {
        if (headStart is not null && await headStart.AnswerAsync(this, cancellationToken).ConfigureAwait(false) is { } early)
            return (early, true, headStart.Took);
        var asked = Time.GetTimestamp();
        var capabilities = await GetCapabilitiesAsync(scope, cancellationToken).ConfigureAwait(false);
        return (capabilities, false, Time.GetElapsedTime(asked));
    }

    public Task<PlaybackDecision> StartAsync(PlaybackStartRequestV3 request, IPlaybackInstallationId installation,
        CancellationToken cancellationToken = default) => StartAsync(request, installation, null, cancellationToken);

    /// <param name="headStart">What was asked for this start already (<see cref="BeginStart"/>).</param>
    public async Task<PlaybackDecision> StartAsync(PlaybackStartRequestV3 request, IPlaybackInstallationId installation,
        PlaybackHeadStart? headStart, CancellationToken cancellationToken)
    {
        var scope = _captureScope();
        if (request.ProfileId != scope.ProfileId) throw new InvalidOperationException("The playback profile changed.");
        var installationId = InstallationId(installation);
        var (capabilities, early, took) = await GetCapabilitiesAsync(headStart, scope, cancellationToken).ConfigureAwait(false);
        // repository/SequencedPlayback.kt admits only v3 + sequenced progress; never fall back to v1.
        if (capabilities.Allowed != true || capabilities.State != ServerPlaybackState.Available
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
        var asked = Time.GetTimestamp();
        var decision = await PlanAsync("playback.start", null, JsonSerializer.SerializeToUtf8Bytes(request with
            {
                InstallationId = installationId,
                ClientFeatures = features,
                BandwidthEstimateKbps = estimate,
                BandwidthEstimateSource = estimate is null ? null : ConnectionSpeed.ProbeSource,
                LearnedLimit = PlaybackProtocol.LearnedLimit(features, BufferingQualityMode(), IgnoredLimit(request.LearnedLimit)),
                ClientPlaybackContext = request.ClientPlaybackContext.WithoutInactiveClientTransformations(),
            },
            PlaybackJson.Default.PlaybackStartRequestV3), scope, cancellationToken).ConfigureAwait(false);
        LastStart = new(took, early, Time.GetElapsedTime(asked));
        return decision;
    }

    /// <summary>
    /// loginId must be persisted with the saved login, and replaced on a new sign-in. Load Account first
    /// after restoring tokens, as repository/SequencedPlayback.kt does before admitting playback.
    /// </summary>
    public PlaybackProgressReporter CreateProgressReporter(IPlaybackInstallationId installation, IPlaybackJournal journal,
        string loginId, TimeProvider? time = null)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(loginId);
        var scope = _captureScope();
        if (string.IsNullOrWhiteSpace(scope.AccountId))
            throw new InvalidOperationException("Load the signed-in account before creating a playback reporter.");
        var owner = new PlaybackJournalOwner(Server.AbsoluteUri, loginId, scope.AccountId, scope.ProfileId, InstallationId(installation));
        return new(this, journal, owner, scope, time ?? TimeProvider.System);
    }

    /// <summary>The attempt's start negotiated <paramref name="feature"/> with the server (buffering_quality_v1, subrip_sidecar_v1).</summary>
    public bool Negotiated(string playbackAttemptId, string feature) =>
        _negotiated is { } negotiated && negotiated.PlaybackAttemptId == playbackAttemptId && negotiated.Added.Contains(feature);

    /// <summary>The speed-test estimate the attempt's start sent, or null.</summary>
    public int? StartEstimateKbps(string playbackAttemptId) =>
        _negotiated is { } negotiated && negotiated.PlaybackAttemptId == playbackAttemptId ? negotiated.BandwidthEstimateKbps : null;

    public Task<PlaybackDecision> ReplanAsync(string sessionId, PlaybackReplanRequestV3 request, IPlaybackInstallationId installation,
        CancellationToken cancellationToken = default)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(sessionId);
        var features = PlaybackProtocol.ReplanFeatures(request, _negotiated);
        if (Speed.IgnoreLimits) request = request with { BandwidthEstimateKbps = null };
        return PlanAsync("playback.replan", sessionId, JsonSerializer.SerializeToUtf8Bytes(
            PlaybackProtocol.BufferingQualityFields(request, features) with
            {
                InstallationId = InstallationId(installation),
                ClientFeatures = features,
                LearnedLimit = PlaybackProtocol.LearnedLimit(features, BufferingQualityMode(), IgnoredLimit(request.LearnedLimit)),
                ClientPlaybackContext = request.ClientPlaybackContext.WithoutInactiveClientTransformations(),
            }, PlaybackJson.Default.PlaybackReplanRequestV3),
            _captureScope(), cancellationToken);
    }

    private string? IgnoredLimit(string? requested) => Speed.IgnoreLimits ? PlaybackProtocol.LearnedLimitIgnore : requested;

    /// <summary>
    /// Asks for a plan, once: whatever becomes of the request, a rejected login included, only the player may send another
    /// (PlaybackV2Api.kt singleAttempt). The session of a start is null.
    /// </summary>
    private async Task<PlaybackDecision> PlanAsync(string call, string? sessionId, byte[] body, PlaybackRequestScope scope,
        CancellationToken cancellationToken)
    {
        var response = await _native.CallAsync(call, BaleCoreApiJson.Default.PlaybackDecision, cancellationToken, arguments =>
        {
            if (sessionId is not null) arguments.WriteString("session", sessionId);
            arguments.WriteString("body", body);
        }, scope.Request, renewsLogin: false).ConfigureAwait(false);
        scope.Request.CheckCurrent();
        return response ?? throw new InvalidDataException("The server returned no playback decision.");
    }

    /// <summary>The reporter sends a sample again if it must; only a renewed login sends this one again here.</summary>
    internal async Task<PlaybackMutation> ProgressAsync(string sessionId, PlaybackProgressV2 progress, PlaybackRequestScope scope,
        CancellationToken cancellationToken) =>
        await ReportAsync("playback.progress", sessionId, SampleJson(progress.InstallationId, progress.Sequence, progress.Position, progress.IsPaused),
            renewsLogin: true, scope, cancellationToken).ConfigureAwait(false)
        ?? throw new InvalidDataException("The server returned no playback progress receipt.");

    /// <summary>Sent once, as <see cref="PlanAsync"/>.</summary>
    internal async Task<PlaybackMutation> StopAsync(string sessionId, PlaybackStopV2 stop, PlaybackRequestScope scope,
        CancellationToken cancellationToken) =>
        await ReportAsync("playback.stop", sessionId, SampleJson(stop.InstallationId, stop.Sequence, stop.Position, stop.IsPaused, stop.StopId),
            renewsLogin: false, scope, cancellationToken).ConfigureAwait(false)
        ?? throw new InvalidDataException("The server returned no playback stop receipt.");

    private async Task<PlaybackMutation?> ReportAsync(string call, string sessionId, byte[] body, bool renewsLogin, PlaybackRequestScope scope,
        CancellationToken cancellationToken)
    {
        var response = await _native.CallAsync(call, BaleCoreApiJson.Default.PlaybackMutation, cancellationToken, arguments =>
        {
            arguments.WriteString("session", sessionId);
            arguments.WriteString("body", body);
        }, scope.Request, renewsLogin).ConfigureAwait(false);
        scope.Request.CheckCurrent();
        return response;
    }

    /// <summary>Where a play is (apiv2 PlaybackProgressBody) or, with the id of its stop, where it ended (PlaybackStopBody).</summary>
    private static byte[] SampleJson(string installationId, long? sequence, double? position, bool? isPaused, string? stopId = null)
    {
        var body = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(body))
        {
            json.WriteStartObject();
            json.WriteString("installation_id", installationId);
            if (isPaused is { } paused) json.WriteBoolean("is_paused", paused);
            if (position is { } seconds) json.WriteNumber("position", seconds);
            if (sequence is { } number) json.WriteNumber("sequence", number);
            if (stopId is not null) json.WriteString("stop_id", stopId);
            json.WriteEndObject();
        }
        return body.WrittenSpan.ToArray();
    }

    internal static string InstallationId(IPlaybackInstallationId installation)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(installation.InstallationId);
        return installation.InstallationId;
    }
}
