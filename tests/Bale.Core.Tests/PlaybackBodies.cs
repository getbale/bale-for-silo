using System.Runtime.CompilerServices;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>Asks Rust for a play's body or one of its rules, without a server (native/bale-core/src/player_session/body_probe.rs).</summary>
internal static class PlaybackProbe
{
    /// <summary>The names and numbers of the shapes in Reference/PlaybackRequests.cs.</summary>
    internal static readonly JsonSerializerOptions Json = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals, DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        TypeInfoResolver = new DefaultJsonTypeInfoResolver(),
    };

    public static T Ask<T>(string name, object input)
    {
        var answer = BaleCoreNative.Call("player_session.probe", writer =>
        {
            writer.WriteString("name", name);
            writer.WritePropertyName("input");
            JsonSerializer.Serialize(writer, input, Json);
        }, BaleCoreJson.Default.JsonElement);
        // A body is an object: a text is the name of what is wrong with the question.
        if (typeof(T) != typeof(string) && answer.ValueKind == JsonValueKind.String) throw Invalid(answer.GetString()!);
        return answer.Deserialize<T>(Json)!;
    }

    /// <summary>A body comes as a copy of its own: the same is what says the same.</summary>
    public static void AssertSame(object? expected, object? actual) =>
        Assert.Equal(JsonSerializer.Serialize(expected, Json), JsonSerializer.Serialize(actual, Json));

    private static Exception Invalid(string mistake) => mistake switch
    {
        "no_identity" => new InvalidDataException("The playback plan has no recovery identity."),
        "count" or "position" or "tracks" or "audio" or "subtitle" or "channels" => new ArgumentOutOfRangeException(mistake),
        "no_file" or "no_profile" or "no_attempt" or "software_decoder" => new ArgumentException(mistake),
        _ => new InvalidOperationException(mistake),
    };
}

/// <summary>The body of a start (start_body.rs), before it is known what the server offers.</summary>
internal static class PlaybackStartBuilder
{
    public static PlaybackStartRequestV3 Build(ItemDetail detail, PlaybackSelection selection, string profileId,
        string attemptId, double? startPosition, DeviceCapabilities device, ClientIdentity identity)
    {
        var start = PlaybackStart.Of(detail, selection, profileId, startPosition, device, identity);
        return Build(start.FileId, profileId, attemptId, startPosition, selection, device, identity, start.ManagesDynamicRange);
    }

    public static PlaybackStartRequestV3 Build(string fileId, string profileId, string attemptId, double? startPosition,
        PlaybackSelection selection, DeviceCapabilities device, ClientIdentity identity, bool managesDynamicRange = false) =>
        PlaybackProbe.Ask<PlaybackStartRequestV3>("start_body",
            new { fileId, profileId, attemptId, startPosition, selection, device, identity, managesDynamicRange });

    public static PlaybackDeviceContext DeviceContext(ClientIdentity identity) =>
        Build("file", "profile", "attempt-id", 0, PlaybackSelection.Auto, ConsoleEvidence.Default, identity).ClientPlaybackContext.Device;

    public static IReadOnlyList<string> OriginalClaims(DeviceCapabilities device) =>
        Build("file", "profile", "attempt-id", 0, PlaybackSelection.Auto, device, PlaybackTestSupport.Identity)
            .ClientPlaybackContext.Deliveries["original_http"].ValidatedClaims;

    /// <summary>What goes to the server for <paramref name="request"/> (features.rs, <c>negotiate_start</c>).</summary>
    public static PlaybackStartRequestV3 Sent(PlaybackStartRequestV3 request, IReadOnlyList<string>? serverFeatures) =>
        PlaybackProbe.Ask<PlaybackStartRequestV3>("sent_start",
            new { request, installationId = "installation", serverFeatures, speed = false, mode = "ask", ignoreLimits = false });

    /// <summary>One way of delivery only (delivery_choice.rs).</summary>
    public static PlaybackStartRequestV3 Forced(string delivery, PlaybackStartRequestV3 start) =>
        PlaybackProbe.Ask<PlaybackStartRequestV3>("delivery", new { delivery, start });
}

/// <summary>The bodies that ask for another plan (replan_body.rs), and what a play makes of the answer (adoption.rs).</summary>
internal static class PlaybackReplan
{
    public static PlaybackReplanRequestV3 ForFailure(PlaybackStartRequestV3 start, PlaybackPlan plan, string planAttemptId,
        IReadOnlyList<string> priorAttemptedKeys, int attemptCount, double sourcePositionSeconds, PlaybackFailureV3 failure,
        PlaybackRouteDecision? failedRoute = null) => PlaybackProbe.Ask<PlaybackReplanRequestV3>("replan.failure",
            new { start, plan, planAttemptId, priorAttemptedKeys, attemptCount, sourcePositionSeconds, failure, route = failedRoute });

    public static PlaybackReplanRequestV3 ForToneMapFailure(PlaybackStartRequestV3 start, PlaybackPlan plan, string planAttemptId,
        IReadOnlyList<string> priorAttemptedKeys, int attemptCount, double sourcePositionSeconds) => PlaybackProbe.Ask<PlaybackReplanRequestV3>(
            "replan.tone_map", new { start, plan, planAttemptId, priorAttemptedKeys, attemptCount, sourcePositionSeconds });

    public static PlaybackReplanRequestV3 ForHdrOutputFailure(PlaybackStartRequestV3 start, PlaybackPlan plan, string planAttemptId,
        IReadOnlyList<string> priorAttemptedKeys, int attemptCount, double sourcePositionSeconds) => PlaybackProbe.Ask<PlaybackReplanRequestV3>(
            "replan.hdr_output", new { start, plan, planAttemptId, priorAttemptedKeys, attemptCount, sourcePositionSeconds });

    public static PlaybackReplanRequestV3 ForSeek(PlaybackStartRequestV3 start, PlaybackPlan plan, string planAttemptId,
        IReadOnlyList<string> priorAttemptedKeys, int attemptCount, double sourcePositionSeconds) => PlaybackProbe.Ask<PlaybackReplanRequestV3>(
            "replan.seek", new { start, plan, planAttemptId, priorAttemptedKeys, attemptCount, sourcePositionSeconds });

    public static PlaybackReplanRequestV3 ForTrackChange(PlaybackStartRequestV3 start, PlaybackPlan plan, string planAttemptId,
        IReadOnlyList<string> priorAttemptedKeys, int attemptCount, double sourcePositionSeconds, int? audioIndex, int? subtitleIndex) =>
        PlaybackProbe.Ask<PlaybackReplanRequestV3>("replan.tracks",
            new { start, plan, planAttemptId, priorAttemptedKeys, attemptCount, sourcePositionSeconds, audioIndex, subtitleIndex });

    public static PlaybackReplanRequestV3 ForQualityChange(PlaybackStartRequestV3 start, PlaybackPlan plan, string planAttemptId,
        IReadOnlyList<string> priorAttemptedKeys, int attemptCount, double sourcePositionSeconds, BufferingQualityReplan change) =>
        PlaybackProbe.Ask<PlaybackReplanRequestV3>("replan.quality",
            new { start, plan, planAttemptId, priorAttemptedKeys, attemptCount, sourcePositionSeconds, change });

    public static PlaybackReplanRequestV3 WithClientReplan(PlaybackReplanRequestV3 request, BufferingQualityReplan? client) =>
        PlaybackProbe.Ask<PlaybackReplanRequestV3>("replan.with_client", new { request, client });

    public static PlaybackReplanRequestV3 ForAudioReport(PlaybackReplanRequestV3 request) =>
        PlaybackProbe.Ask<PlaybackReplanRequestV3>("replan.audio_report", new { request });

    public static PlaybackSentFailure Classify(int? hresult, bool isDecoderError, bool isNetworkError) =>
        PlaybackProbe.Ask<PlaybackSentFailure>("classify", new { hresult, isDecoderError, isNetworkError });

    public static bool KeepsTransport(PlaybackPlan playing, PlaybackPlan answer) => TransportChange(playing, answer) is null;

    public static string? TransportChange(PlaybackPlan playing, PlaybackPlan answer) =>
        PlaybackProbe.Ask<string?>("transport_change", new { playing, answer });

    public static string? AudioReportChange(PlaybackPlan playing, PlaybackPlan answer) =>
        PlaybackProbe.Ask<string?>("audio_report_change", new { playing, answer });

    public static bool SwitchesAudioLocally(PlaybackPlan? plan, int audioIndex) =>
        PlaybackProbe.Ask<bool>("switches_audio_locally", new { plan, audioIndex });

    /// <summary>The plan plays the track from now on too: <paramref name="plan"/> is changed, as Rust changes its own.</summary>
    public static PlaybackStartRequestV3 WithLocalAudio(PlaybackStartRequestV3 start, PlaybackPlan plan, int audioIndex)
    {
        var switched = PlaybackProbe.Ask<Switched>("with_local_audio", new { start, plan, audioIndex });
        (plan.SelectedTracks ??= new()).Audio = switched.Audio;
        return switched.Start;
    }

    private sealed record Switched(PlaybackStartRequestV3 Start, TrackIdentity Audio);

    public static PlaybackStartRequestV3 WithTracks(PlaybackStartRequestV3 start, SelectedPlaybackTracksV3 tracks) =>
        PlaybackProbe.Ask<PlaybackStartRequestV3>("with_tracks", new { start, tracks });

    /// <summary>What goes to the server for <paramref name="request"/> (features.rs, <c>negotiate_replan</c>).</summary>
    /// <param name="added">The features that the play's start agreed on with the server.</param>
    public static PlaybackReplanRequestV3 Sent(PlaybackReplanRequestV3 request, IReadOnlyList<string>? added = null, string mode = "ask",
        bool ignoreLimits = false) => PlaybackProbe.Ask<PlaybackReplanRequestV3>("sent_replan",
            new { request, installationId = "installation", added = added ?? [], mode, ignoreLimits });
}

/// <summary>Sends bodies that a test made itself, over the way that a play's own take.</summary>
internal static class PlaybackBodies
{
    /// <summary>The last start that each client's server let play, by the name of its attempt.</summary>
    private static readonly ConditionalWeakTable<PlaybackClient, Dictionary<string, PlaybackAttempt>> Plays = [];

    public static async Task<PlaybackDecision> StartAsync(this PlaybackClient client, PlaybackStartRequestV3 request,
        IPlaybackInstallationId installation, CancellationToken cancellationToken = default) =>
        (await client.StartAsync(request, installation, null, cancellationToken)).Decision;

    public static async Task<PlaybackStarted> StartAsync(this PlaybackClient client, PlaybackStartRequestV3 request,
        IPlaybackInstallationId installation, PlaybackHeadStart? headStart, CancellationToken cancellationToken = default)
    {
        var started = await client.StartAsync(request.ProfileId, json => Write(json, "body", request), installation, headStart, cancellationToken);
        if (started.Attempt is { } play) Plays.GetOrCreateValue(client)[request.PlaybackAttemptId] = play;
        return started;
    }

    /// <summary>Asks for the play that started with this attempt's name, or for one that nobody asked the server for.</summary>
    public static async Task<PlaybackDecision> ReplanAsync(this PlaybackClient client, string sessionId, PlaybackReplanRequestV3 request,
        IPlaybackInstallationId installation, CancellationToken cancellationToken = default)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(sessionId);
        var player = client.OpenPlayer();
        var attempt = Plays.TryGetValue(client, out var plays) && plays.TryGetValue(request.PlaybackAttemptId, out var play)
            ? play.Number : PlayOf(player, sessionId, request, installation);
        var answer = await player.AskAsync(json =>
        {
            json.WriteString("ask", "new_plan");
            json.WriteNumber("attempt", attempt);
            json.WriteString("kind", "body");
            Write(json, "body", request);
            client.WriteLimits(json);
        }, BaleCoreApiJson.Default.PlaybackNewPlan, cancellationToken);
        return answer.Decision;
    }

    /// <summary>A play of this session that no server was asked for, with this start and plan.</summary>
    public static PlaybackAttempt Assume(this PlaybackClient client, string sessionId, PlaybackStartRequestV3 start, PlaybackPlan plan,
        IPlaybackInstallationId installation, IReadOnlyList<string>? serverFeatures = null)
    {
        var player = client.OpenPlayer();
        var decision = new PlaybackDecision
        {
            Outcome = "playable", SessionId = sessionId, PlaybackPlan = plan, ServerFeatures = serverFeatures?.ToList(),
        };
        var number = Assumed(player, start, decision, installation);
        var decoders = start.ClientCapabilities.VideoDecode.ToArray();
        var asked = new PlaybackAsked(start.FileId, start.AudioTrackId, start.AudioTrackIndex, start.SubtitleTrackIndex, start.QualityPreference,
            ConsoleToneMapPolicy.HasHdrOutput(start.ClientPlaybackContext.Output.HdrDetails), decoders);
        return new(client, player, number, decision, asked);
    }

    private static ulong PlayOf(BaleCoreApi.Player player, string sessionId, PlaybackReplanRequestV3 request, IPlaybackInstallationId installation) =>
        Assumed(player, new("file", "profile", request.PlaybackAttemptId, request.ClientFeatures, request.ClientCapabilities, request.ClientPlaybackContext),
            new()
            {
                Outcome = "playable", SessionId = sessionId,
                PlaybackPlan = new() { PlanId = request.FailedPlanId, PlanAttemptKey = request.PlanAttemptKey, Stream = new() { Url = "/stream" } },
            }, installation);

    private static ulong Assumed(BaleCoreApi.Player player, PlaybackStartRequestV3 start, PlaybackDecision decision, IPlaybackInstallationId installation) =>
        player.Tell(json =>
        {
            json.WriteString("ask", "assume");
            Write(json, "start", start);
            json.WriteString("installation", PlaybackClient.InstallationId(installation));
            json.Strings("added", []);
            Write(json, "decision", decision);
        }, JsonMetadataServices.CreateValueInfo<ulong>(PlaybackProbe.Json, JsonMetadataServices.UInt64Converter));

    private static void Write(Utf8JsonWriter json, string name, object value)
    {
        json.WritePropertyName(name);
        JsonSerializer.Serialize(json, value, PlaybackProbe.Json);
    }
}
