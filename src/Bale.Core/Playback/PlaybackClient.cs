using System.Text.Json;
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
/// What a viewer's player asks its server. The play itself, from the start to the last word, is in Rust
/// (native/bale-core/src/player_session.rs): each request is sent as the profile whose play it is, and its answer counts only
/// while that profile is still the acting one. What is known of the connection comes from here (PlaybackClient.ConnectionSpeed.cs).
/// </summary>
public sealed partial class PlaybackClient
{
    private readonly BaleCoreApi _native;
    private readonly Func<PlaybackRequestScope> _captureScope;
    private readonly PlaybackMedia.HeaderCapture? _captureHeaders;
    private readonly Lock _playerGate = new();
    private BaleCoreApi.Player? _player;
    internal Uri Server { get; }

    /// <summary>The profile's buffering-quality mode for this device; SiloClient wires it to its settings feed.</summary>
    internal Func<Settings.BufferingQualityMode> BufferingQualityMode { get; set; } = () => Settings.BufferingQualityModes.Default;

    internal PlaybackClient(BaleCoreApi native, Uri server, Func<PlaybackRequestScope> captureScope,
        PlaybackMedia.HeaderCapture? captureHeaders = null)
    {
        _native = native;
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
        return new(Server, scope, plan, uri, _captureHeaders);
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

    /// <summary>What the acting viewer has with the server. Another login or profile is another one, and ends the last.</summary>
    /// <param name="withoutJournal">A journal is opened for one only once.</param>
    private BaleCoreApi.Player Player(PlaybackRequestScope scope, bool withoutJournal = false)
    {
        lock (_playerGate)
        {
            if (_player is { IsCurrent: true } current && !(withoutJournal && current.HasJournal)) return current;
            _player?.Dispose();
            return _player = new(_native, scope.Request, json => json.WriteString("profile_id", scope.ProfileId));
        }
    }

    internal BaleCoreApi.Player OpenPlayer() => Player(_captureScope());

    /// <summary>
    /// Sends the first request of a start now, before the player knows the rest of it. <see cref="StartAsync"/> takes what comes
    /// of it. Never fails.
    /// </summary>
    public PlaybackHeadStart BeginStart()
    {
        PlaybackRequestScope? scope = null;
        try { scope = _captureScope(); }
        catch (InvalidOperationException) { /* Nobody is signed in: the start itself says so. */ }
        return new(scope is null ? null : Player(scope));
    }

    /// <summary>What the server offers: <paramref name="headStart"/>'s answer, or asked for now when that doesn't count.</summary>
    public async Task<ServerPlaybackCapabilities> GetCapabilitiesAsync(PlaybackHeadStart? headStart, CancellationToken cancellationToken = default) =>
        (await OfferAsync(OpenPlayer(), headStart, null, cancellationToken).ConfigureAwait(false)).Capabilities;

    /// <param name="starts">Writes who starts: they are told whether they may.</param>
    private static Task<PlaybackOffer> OfferAsync(BaleCoreApi.Player player, PlaybackHeadStart? headStart, Action<Utf8JsonWriter>? starts,
        CancellationToken cancellationToken)
    {
        var early = headStart?.For(player);
        return player.AskAsync(json =>
        {
            json.WriteString("ask", "offer");
            if (early is { } number) json.WriteNumber("head_start", number);
            if (starts is null) return;
            json.WriteStartObject("starts");
            starts(json);
            json.WriteEndObject();
        }, BaleCoreApiJson.Default.PlaybackOffer, cancellationToken);
    }

    /// <summary>
    /// Asks for a play, once: whatever becomes of the request, a rejected login included, only the player may send another. Bale
    /// plays only with the server's numbered progress, and never falls back to an older protocol.
    /// </summary>
    /// <param name="headStart">What was asked for this start already (<see cref="BeginStart"/>).</param>
    public async Task<PlaybackStarted> StartAsync(PlaybackStart start, IPlaybackInstallationId installation,
        PlaybackHeadStart? headStart = null, CancellationToken cancellationToken = default) =>
        await StartAsync(start.ProfileId, start.Write, installation, headStart, cancellationToken).ConfigureAwait(false);

    /// <param name="request">Writes what the play asks for (plays.rs's <c>StartQuestion</c>).</param>
    internal async Task<PlaybackStarted> StartAsync(string profileId, Action<Utf8JsonWriter> request, IPlaybackInstallationId installation,
        PlaybackHeadStart? headStart, CancellationToken cancellationToken)
    {
        var player = OpenPlayer();
        var installationId = InstallationId(installation);
        var offer = await OfferAsync(player, headStart, json =>
        {
            json.WriteString("profile_id", profileId);
            json.WriteString("installation", installationId);
        }, cancellationToken).ConfigureAwait(false);
        var (sendsEstimates, estimate) = ReadConnection(offer.Capabilities);
        var started = await player.AskAsync(json =>
        {
            json.WriteString("ask", "start");
            request(json);
            json.WriteString("installation", installationId);
            json.Strings("server_features", offer.Capabilities.Features ?? []);
            json.WriteStartObject("connection");
            json.WriteBoolean("sends_estimates", sendsEstimates);
            json.Number("estimate_kbps", estimate);
            WriteLimits(json);
            json.WriteEndObject();
        }, BaleCoreApiJson.Default.PlaybackStartAnswer, cancellationToken).ConfigureAwait(false);
        var times = new PlaybackStartTimes(TimeSpan.FromMilliseconds(offer.TookMs), offer.IsEarly, TimeSpan.FromMilliseconds(started.TookMs));
        var attempt = started is { Attempt: { } number, Asked: { } asked } ? new PlaybackAttempt(this, player, number, started.Decision, asked) : null;
        return new(started.Decision, attempt, started.EstimateKbps, times);
    }

    /// <summary>
    /// Speed test (connection_speed_v1): a start on an unmetered link sends the highest current reading. Without one the server
    /// fills in its own.
    /// </summary>
    private (bool SendsEstimates, int? EstimateKbps) ReadConnection(ServerPlaybackCapabilities capabilities)
    {
        if (!Speed.EstimatesEnabled || !ConnectionSpeed.Offered(capabilities.Features) || Speed.Metered) return (false, null);
        Speed.Update(Schedule(capabilities), null);
        return (true, Speed.IgnoreLimits ? null : Speed.StartEstimate(DateTimeOffset.UtcNow));
    }

    /// <summary>How far a request keeps to the speed that the server holds the connection for (features.rs's <c>Limits</c>).</summary>
    internal void WriteLimits(Utf8JsonWriter json)
    {
        json.WriteStartObject("limits");
        json.WriteString("mode", Settings.BufferingQualityModes.Wire(BufferingQualityMode()));
        json.WriteBoolean("ignored", Speed.IgnoreLimits);
        json.WriteEndObject();
    }

    /// <summary>
    /// loginId must be persisted with the saved login, and replaced on a new sign-in. Load Account first
    /// after restoring tokens, as repository/SequencedPlayback.kt does before admitting playback.
    /// </summary>
    /// <param name="journal">The journal's file in the app's private folder; null keeps it in memory only.</param>
    public PlaybackProgressReporter CreateProgressReporter(IPlaybackInstallationId installation, string? journal, string loginId)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(loginId);
        var scope = _captureScope();
        if (string.IsNullOrWhiteSpace(scope.AccountId))
            throw new InvalidOperationException("Load the signed-in account before creating a playback reporter.");
        return new(Player(scope, withoutJournal: true), scope, Server.AbsoluteUri, loginId, InstallationId(installation), journal);
    }

    internal static string InstallationId(IPlaybackInstallationId installation)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(installation.InstallationId);
        return installation.InstallationId;
    }
}

/// <summary>What came of a start.</summary>
/// <param name="Attempt">Null when the server doesn't let it play; <paramref name="Decision"/> says why.</param>
/// <param name="EstimateKbps">The speed test's reading that the start sent, for its plan's summary.</param>
/// <param name="Times">For the log.</param>
public sealed record PlaybackStarted(PlaybackDecision Decision, PlaybackAttempt? Attempt, int? EstimateKbps, PlaybackStartTimes Times);

/// <summary>The answer to <c>offer</c> (head_start.rs).</summary>
internal sealed record PlaybackOffer(ServerPlaybackCapabilities Capabilities, bool IsEarly, double TookMs);

/// <summary>The answer to <c>start</c> (plays.rs's <c>Started</c>).</summary>
internal sealed record PlaybackStartAnswer(PlaybackDecision Decision, ulong? Attempt, PlaybackAsked? Asked, int? EstimateKbps, double TookMs);
