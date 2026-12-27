using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// One play as the server knows it. What it asked for, its plan and the plans that failed are in Rust
/// (native/bale-core/src/player_session/attempt.rs), which makes every request for another plan of them. Here is a copy of
/// what the player reads. The answer to such a request changes nothing until the player takes it (<see cref="Take"/>).
/// </summary>
public sealed class PlaybackAttempt
{
    private readonly PlaybackClient? _client;
    private readonly BaleCoreApi.Player? _player;

    internal PlaybackAttempt(PlaybackClient client, BaleCoreApi.Player player, ulong number, PlaybackDecision decision, PlaybackAsked asked)
    {
        (_client, _player, Number) = (client, player, number);
        Plan = decision.PlaybackPlan!;
        ServerFeatures = decision.ServerFeatures ?? [];
        Asked = asked;
    }

    private PlaybackAttempt(PlaybackPlan plan, PlaybackAsked asked) => (Plan, Asked) = (plan, asked);

    /// <summary>Debugging: a file that plays without a server. Nothing can be asked for it.</summary>
    public static PlaybackAttempt WithoutServer(string fileId, DeviceCapabilities device, PlaybackPlan plan) =>
        new(plan, new(fileId, null, null, null, "auto", ConsoleToneMapPolicy.HasHdrOutput(device.Hdr), device.VideoDecode.ToArray()));

    /// <summary>Debugging: that file, once it was read.</summary>
    public PlaybackAttempt WithPlan(PlaybackPlan plan) => new(plan, Asked);

    /// <summary>The play's, by which Rust knows it.</summary>
    internal ulong Number { get; }

    /// <summary>The plan that plays.</summary>
    public PlaybackPlan Plan { get; private set; }

    public IReadOnlyList<string> ServerFeatures { get; private set; } = [];

    public PlaybackAsked Asked { get; private set; }

    /// <summary>
    /// The same route from <paramref name="position"/>. It costs none of the recoveries and holds nothing against the plan that
    /// plays.
    /// </summary>
    /// <param name="kept">The quality that a new plan keeps after a lowering (<see cref="BufferingQualityController.ClientReplan"/>).</param>
    public Task<PlaybackNewPlan> AskForSeekAsync(double position, BufferingQualityReplan? kept, CancellationToken cancellationToken) =>
        AskAsync("seek", position, null, kept, cancellationToken);

    /// <summary>Other tracks from <paramref name="position"/> on. Null keeps what plays, and subtitle -1 is Off; the places are the catalog's.</summary>
    public Task<PlaybackNewPlan> AskForTracksAsync(double position, int? audioIndex, int? subtitleIndex, BufferingQualityReplan? kept,
        CancellationToken cancellationToken) => AskAsync("tracks", position, json =>
        {
            json.Number("audio", audioIndex);
            json.Number("subtitle", subtitleIndex);
        }, kept, cancellationToken);

    /// <summary>Tells the server which track plays after the player switched the audio itself. No limit of the connection applies.</summary>
    public Task<PlaybackNewPlan> ReportAudioAsync(double position, int audioIndex, BufferingQualityReplan? kept, CancellationToken cancellationToken) =>
        AskAsync("audio_report", position, json => json.WriteNumber("audio", audioIndex), kept, cancellationToken);

    /// <summary>The buffering controller's change of quality (<see cref="BufferingQualityController"/>).</summary>
    public Task<PlaybackNewPlan> AskForQualityAsync(double position, BufferingQualityReplan step, CancellationToken cancellationToken) =>
        AskAsync("quality", position, json => Write(json, "step", step), null, cancellationToken);

    /// <summary>
    /// Another plan after something failed. What the console can't do after all is no longer offered (replan_body.rs,
    /// <c>after_failure</c>).
    /// </summary>
    /// <param name="failure">What the player knows of it; null: what Windows' player reported.</param>
    /// <param name="route">How it was played.</param>
    public Task<PlaybackNewPlan> AskForRecoveryAsync(double position, PlaybackFailureV3? failure, int hresult, bool isDecoder, bool isNetwork,
        PlaybackRouteDecision? route, BufferingQualityReplan? kept, CancellationToken cancellationToken) =>
        AskAsync("failure", position, json =>
        {
            if (failure is not null)
            {
                json.WriteStartObject("failure");
                json.WriteString("classification", failure.Classification);
                json.Text("message", failure.Message);
                json.WriteBoolean("audio_decoder_unsupported", failure.AudioDecoderUnsupported);
                json.WriteEndObject();
            }
            json.WriteNumber("hresult", hresult);
            json.WriteBoolean("is_decoder", isDecoder);
            json.WriteBoolean("is_network", isNetwork);
            if (route is not null) Write(json, route);
        }, kept, cancellationToken);

    /// <summary>Another plan because the display didn't switch to HDR: the server maps the range.</summary>
    public Task<PlaybackNewPlan> AskForSdrAsync(double position, BufferingQualityReplan? kept, CancellationToken cancellationToken) =>
        AskAsync("hdr_output", position, null, kept, cancellationToken);

    /// <summary>The last question once more, word for word, when it got no response: the server then repeats its answer.</summary>
    public Task<PlaybackNewPlan> AskAgainAsync(CancellationToken cancellationToken) => AskAsync("again", null, null, null, cancellationToken);

    /// <summary>The play goes on with this plan.</summary>
    public void Take(PlaybackNewPlan answer)
    {
        Asked = Tell("take_plan", json => json.WriteNumber("answer", answer.Number));
        Plan = answer.Decision.PlaybackPlan!;
        ServerFeatures = answer.Decision.ServerFeatures ?? [];
    }

    /// <summary>
    /// The original has every audio track in it, so the player switches by itself. A remux or transcode has only the one it was
    /// made with (adoption.rs, <c>switches_audio_itself</c>).
    /// </summary>
    public bool SwitchesAudioItself(int audioIndex) => Player.Tell(json =>
    {
        Write(json, "switches_audio");
        json.WriteNumber("audio", audioIndex);
    }, BaleCoreApiJson.Default.Boolean);

    /// <summary>The player switched the audio itself: the plan and every later request name the track that plays.</summary>
    public void SwitchedAudio(int audioIndex)
    {
        Asked = Tell("switched_audio", json => json.WriteNumber("audio", audioIndex));
        Plan.SelectedTracks ??= new SelectedTracks();
        Plan.SelectedTracks.Audio = new TrackIdentity { Id = Asked.AudioTrackId, Index = Asked.AudioTrackIndex };
    }

    /// <summary>
    /// The viewer picked a track of the file. It waits for a plan that plays it, and a newer pick of its kind takes its place
    /// (native/bale-core/src/player_session/track_picks.rs).
    /// </summary>
    /// <param name="index">As <see cref="AskForTracksAsync"/> takes it: subtitle -1 is Off.</param>
    public PlayerTrackPick PickTrack(PlayerTrackKind kind, int index) => Player.Tell(json =>
    {
        Write(json, "picks_track");
        json.WriteString("kind", BaleCoreTracks.Word(kind));
        json.WriteNumber("index", index);
    }, BaleCoreApiJson.Default.PlayerTrackPick);

    /// <summary>The change that this pick asked for was refused, failed or was given up. A newer pick stays.</summary>
    public void RefuseTrack(PlayerTrackPick pick) => _player?.TryTell(json =>
    {
        Write(json, "refuses_track");
        json.WriteNumber("pick", pick.Pick);
    });

    /// <summary>The picks that play now, each once, with what remembers them for <paramref name="title"/>. The others wait on.</summary>
    public PlayerTrackPlayed[] TakePlayedTracks(ItemDetail title) => _player?.PlayedTracks(Number, title.Files.Title) ?? [];

    /// <summary>Keeps how the server knows the plan that plays now, for its summary: by the time it ends the play has another.</summary>
    public PlaybackPlanRecord RememberPlan()
    {
        var remembered = Player.Tell(json => Write(json, "remember_plan"), BaleCoreApiJson.Default.PlaybackPlanRemembered);
        return new(Player, remembered.Plan, remembered.IsWanted);
    }

    /// <summary>
    /// Calls Rust with the player's session there and this play's number in it. Both are 0 for a play without a server, and once
    /// the player is closed. The session is only good during the call.
    /// </summary>
    public T InRust<T>(Func<(nint Session, ulong Attempt), T> call) =>
        _player is null ? call(default) : _player.WithSession(session => call(session == 0 ? default : (session, Number)));

    /// <summary>The play is over.</summary>
    public void Forget() => _player?.TryTell(json => Write(json, "forget"));

    private BaleCoreApi.Player Player => _player ?? throw new InvalidOperationException("This play has no server.");

    private Task<PlaybackNewPlan> AskAsync(string kind, double? position, Action<Utf8JsonWriter>? members, BufferingQualityReplan? kept,
        CancellationToken cancellationToken) => Player.AskAsync(json =>
        {
            Write(json, "new_plan");
            json.WriteString("kind", kind);
            // JSON has no way to write another.
            if (position is { } place && double.IsFinite(place)) json.WriteNumber("position", place);
            members?.Invoke(json);
            if (kept is not null) Write(json, "lowered", kept);
            _client!.WriteLimits(json);
        }, BaleCoreApiJson.Default.PlaybackNewPlan, cancellationToken);

    private PlaybackAsked Tell(string note, Action<Utf8JsonWriter> members) => Player.Tell(json =>
    {
        Write(json, note);
        members(json);
    }, BaleCoreApiJson.Default.PlaybackAsked);

    private void Write(Utf8JsonWriter json, string ask)
    {
        json.WriteString("ask", ask);
        json.WriteNumber("attempt", Number);
    }

    /// <summary>replan_body.rs's <c>QualityStep</c>.</summary>
    private static void Write(Utf8JsonWriter json, string name, BufferingQualityReplan step)
    {
        json.WriteStartObject(name);
        json.WriteString("operation", step.Operation);
        json.WriteString("quality_preference", step.QualityPreference);
        json.Number("bandwidth_estimate_kbps", step.BandwidthEstimateKbps);
        json.Text("bandwidth_estimate_source", step.BandwidthEstimateSource);
        json.Text("learned_limit", step.LearnedLimit);
        json.Number("observed_throughput_kbps", step.ObservedThroughputKbps);
        json.WriteEndObject();
    }

    /// <summary>withdraw.rs's <c>FailedRoute</c>.</summary>
    private static void Write(Utf8JsonWriter json, PlaybackRouteDecision route)
    {
        json.WriteStartObject("route");
        json.WriteBoolean("console_tone_map", route.ConsoleToneMap);
        json.WriteBoolean("use_ffmpeg", route.UseFfmpeg);
        json.WriteBoolean("software_video", route.SoftwareVideo);
        json.WriteBoolean("software_audio", route.SoftwareAudio);
        json.Text("video_codec", route.VideoCodec);
        json.Text("audio_codec", route.AudioCodec);
        json.WriteBoolean("dolby_vision_base_layer", route.DolbyVisionBaseLayer);
        json.WriteEndObject();
    }
}

/// <summary>A track that the viewer picked (track_picks.rs's <c>Picked</c>).</summary>
/// <param name="IsPlaying">It plays already: there is nothing to change, only to remember.</param>
public sealed record PlayerTrackPick(ulong Pick, bool IsPlaying);

/// <summary>What the player reads of a play's requests (attempt.rs's <c>Asked</c>).</summary>
/// <param name="HasHdrOutput">The display takes HDR, as far as the play still offers that.</param>
/// <param name="VideoDecode">The decoders that the play still offers: a failure may have withdrawn some.</param>
public sealed record PlaybackAsked(string FileId, string? AudioTrackId, int? AudioTrackIndex, int? SubtitleTrackIndex, string QualityPreference,
    bool HasHdrOutput, VideoDecodeCapability[] VideoDecode);

/// <summary>The server's answer to a request for another plan.</summary>
/// <param name="AttemptCount">How many plans were opened, as the server heard it.</param>
/// <param name="Change">
/// The first thing that the plan changes about the stream that plays, a fixed name for the log. Null: the stream can go on.
/// </param>
/// <param name="SubtitleOpensSource">The plan's subtitle can't come to a stream that is open already.</param>
/// <param name="KeepsRoute">A seek's plan is the same route, so the seek may use it.</param>
public sealed record PlaybackNewPlan(ulong Number, PlaybackDecision Decision, int AttemptCount, string? Change, bool SubtitleOpensSource,
    bool KeepsRoute);

/// <summary>A plan that plays or played, by the number under which Rust knows it.</summary>
public sealed class PlaybackPlanRecord
{
    /// <summary>What a server names that takes summaries (plan_summary.rs).</summary>
    public const string Feature = "playback_plan_summary_v1";

    private readonly BaleCoreApi.Player _player;
    private readonly ulong _number;

    internal PlaybackPlanRecord(BaleCoreApi.Player player, ulong number, bool isWanted) => (_player, _number, IsWanted) = (player, number, isWanted);

    /// <summary>The server takes its summary.</summary>
    public bool IsWanted { get; }

    /// <summary>
    /// Tells the server how the plan went, once. Best effort: nothing sends it again, because the server files the throughput under
    /// the connection that brings it.
    /// </summary>
    /// <returns>Whether the server took it.</returns>
    public Task<bool> SendSummaryAsync(BufferingPlanSummary summary, CancellationToken cancellationToken) => _player.AskAsync(json =>
    {
        json.WriteString("ask", "summary");
        json.WriteNumber("plan", _number);
        json.WriteNumber("played_ms", summary.PlayedMs);
        json.WriteNumber("stall_count", summary.StallCount);
        json.WriteNumber("stall_total_ms", summary.StallTotalMs);
        json.WriteNumber("stall_longest_ms", summary.StallLongestMs);
        json.WriteString("mode", Settings.BufferingQualityModes.Wire(summary.Mode));
        json.WriteString("action", BufferingQualityWire.Action(summary.Action));
        json.Number("delivered_kbps", summary.DeliveredKbps);
        json.Number("bandwidth_estimate_kbps", summary.BandwidthEstimateKbps);
        json.Number("throughput_kbps", summary.ThroughputKbps);
    }, BaleCoreApiJson.Default.Boolean, cancellationToken);
}

/// <summary>plays.rs's <c>Remembered</c>.</summary>
internal sealed record PlaybackPlanRemembered(ulong Plan, bool IsWanted);
