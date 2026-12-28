using System.Text.Json;
using System.Text.Json.Serialization;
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

    /// <summary>
    /// What the player draws for this plan, in a word for the tests: the kind of its file ("ass"), a track of the film itself
    /// ("bitmap stream=3") or "none" (native/bale-core/src/player_subtitles/drawn.rs).
    /// </summary>
    public string DescribeSubtitles(PlaybackPlan plan) => BaleCoreNative.Call("subtitles.in_brief", writer =>
    {
        writer.Server("plan", plan);
        writer.WriteString("server", NativeAddress.Of(Server));
    }, BaleCoreJson.Default.String);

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
    /// Asks for a play, once: whatever becomes of the request, a rejected login included, only the player may send another. Bale
    /// plays only with the server's numbered progress, and never falls back to an older protocol.
    /// </summary>
    public Task<PlaybackStarted> StartAsync(PlaybackStart start, IPlaybackInstallationId installation,
        CancellationToken cancellationToken = default) => StartAsync(start.ProfileId, start.Write, installation, cancellationToken);

    /// <param name="request">Writes what the play asks for (plays.rs's <c>StartQuestion</c>).</param>
    internal async Task<PlaybackStarted> StartAsync(string profileId, Action<Utf8JsonWriter> request, IPlaybackInstallationId installation,
        CancellationToken cancellationToken)
    {
        var player = OpenPlayer();
        var installationId = InstallationId(installation);
        // Who starts is told whether they may.
        var offer = await player.AskAsync(json =>
        {
            json.WriteString("ask", "offer");
            json.WriteStartObject("starts");
            json.WriteString("profile_id", profileId);
            json.WriteString("installation", installationId);
            json.WriteEndObject();
        }, BaleCoreApiJson.Default.PlaybackOffer, cancellationToken).ConfigureAwait(false);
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
        return new(started.Decision, started.Attempt is { } number ? new PlaybackAttempt(this, player, number, started.Decision.PlaybackPlan!) : null);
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
public sealed record PlaybackStarted(PlaybackDecision Decision, PlaybackAttempt? Attempt);

/// <summary>The answer to <c>offer</c> (head_start.rs), as far as the tests read it.</summary>
[JsonUnmappedMemberHandling(JsonUnmappedMemberHandling.Skip)]
internal sealed record PlaybackOffer(ServerPlaybackCapabilities Capabilities);

/// <summary>The answer to <c>start</c> (plays.rs's <c>Started</c>), as far as the tests read it.</summary>
[JsonUnmappedMemberHandling(JsonUnmappedMemberHandling.Skip)]
internal sealed record PlaybackStartAnswer(PlaybackDecision Decision, ulong? Attempt);
