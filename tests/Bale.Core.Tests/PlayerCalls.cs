using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Tests;

/// <summary>
/// What the player asks the server, so that one test can drive <see cref="PlaybackClient"/> and the class it was
/// (<see cref="PlaybackClientReference"/>) alike. Each gives what it got as <see cref="PlayerJson"/>.
/// </summary>
internal interface IPlayerCalls
{
    ConnectionSpeedState Speed { get; }
    Task<object?> CapabilitiesAsync(CancellationToken cancellationToken = default);
    Task<object?> StartAsync(PlaybackStartRequestV3 request);
    Task<object?> ReplanAsync(string sessionId, PlaybackReplanRequestV3 request);
    Task<MarkerTimeline> MarkersAsync(string fileId);
    Task<ConnectionStateV2?> ConnectionAsync();
    /// <param name="probe">Its path on the server.</param>
    Task<ConnectionSpeedTestOutcome> SpeedTestAsync(string probe, ConnectionSpeedTestMode mode, int? targetKbps);
    Task<ConnectionSpeedReport> ReportSpeedAsync(ConnectionProbeReportV2 report);
    Task<bool> ResetLimitAsync();
    /// <summary>Tells the server how a plan of <paramref name="start"/>'s play went.</summary>
    Task<bool> ReportRouteAsync(BufferingPlanSummary summary, PlaybackStartRequestV3 start, string sessionId, PlaybackPlan plan);

    /// <summary>What the player does about a failure: whether the play is over or lost. It asks that of a start and of what follows it.</summary>
    string Meaning(Exception error);
}

internal sealed class PlayerCalls(PlaybackClient player) : IPlayerCalls
{
    private static readonly PlaybackTestSupport.Installation Installation = new();

    public ConnectionSpeedState Speed => player.Speed;
    public async Task<object?> CapabilitiesAsync(CancellationToken cancellationToken) => PlayerJson.Of(await player.GetCapabilitiesAsync(cancellationToken));
    public async Task<object?> StartAsync(PlaybackStartRequestV3 request) => PlayerJson.Of(await player.StartAsync(request, Installation));
    public async Task<object?> ReplanAsync(string sessionId, PlaybackReplanRequestV3 request) =>
        PlayerJson.Of(await player.ReplanAsync(sessionId, request, Installation));
    public Task<MarkerTimeline> MarkersAsync(string fileId) => player.FileMarkersAsync(fileId);

    public Task<ConnectionStateV2?> ConnectionAsync() => player.RefreshConnectionAsync();
    public Task<ConnectionSpeedTestOutcome> SpeedTestAsync(string probe, ConnectionSpeedTestMode mode, int? targetKbps) =>
        player.RunSpeedTestAsync(Schedule(player.Server, probe, targetKbps), mode, default);
    public Task<ConnectionSpeedReport> ReportSpeedAsync(ConnectionProbeReportV2 report) => player.ReportSpeedTestAsync(report, default);
    public Task<bool> ResetLimitAsync() => player.ResetLearnedLimitAsync(default);
    public Task<bool> ReportRouteAsync(BufferingPlanSummary summary, PlaybackStartRequestV3 start, string sessionId, PlaybackPlan plan) =>
        player.Assume(sessionId, start, plan, Installation, [PlaybackPlanRecord.Feature]).RememberPlan().SendSummaryAsync(summary, default);
    public string Meaning(Exception error) => $"{PlaybackServerEnds.From(error)} {PlaybackSessionLoss.IsLost(error)}";

    public static ConnectionSpeedSchedule Schedule(Uri server, string probe, int? targetKbps) =>
        new(new Uri(server, probe), targetKbps, true, TimeSpan.FromDays(7));
}

internal sealed class PlayerCallsReference(PlaybackClientReference player) : IPlayerCalls
{
    private static readonly PlaybackTestSupport.Installation Installation = new();

    public ConnectionSpeedState Speed => player.Speed;
    public async Task<object?> CapabilitiesAsync(CancellationToken cancellationToken) => PlayerJson.Of(await player.GetCapabilitiesAsync(cancellationToken));
    public async Task<object?> StartAsync(PlaybackStartRequestV3 request) => PlayerJson.Of(await player.StartAsync(request, Installation));
    public async Task<object?> ReplanAsync(string sessionId, PlaybackReplanRequestV3 request) =>
        PlayerJson.Of(await player.ReplanAsync(sessionId, request, Installation));
    public Task<MarkerTimeline> MarkersAsync(string fileId) => player.FileMarkersAsync(fileId);

    public Task<ConnectionStateV2?> ConnectionAsync() => player.RefreshConnectionAsync();
    public Task<ConnectionSpeedTestOutcome> SpeedTestAsync(string probe, ConnectionSpeedTestMode mode, int? targetKbps) =>
        player.RunSpeedTestAsync(PlayerCalls.Schedule(player.Server, probe, targetKbps), mode, default);
    public Task<ConnectionSpeedReport> ReportSpeedAsync(ConnectionProbeReportV2 report) => player.ReportSpeedTestAsync(report, default);
    public Task<bool> ResetLimitAsync() => player.ResetLearnedLimitAsync(default);
    public Task<bool> ReportRouteAsync(BufferingPlanSummary summary, PlaybackStartRequestV3 start, string sessionId, PlaybackPlan plan) =>
        player.ReportRouteEventAsync(PlaybackRouteEvents.ForPlanSummary(summary, PlanSummaryContext.From(start.PlaybackAttemptId, sessionId, plan,
            "plan-attempt", [PlaybackPlanRecord.Feature]), Installation.InstallationId, "event")!);
    public string Meaning(Exception error) => $"{PlaybackSessionOver.End(error)} {PlaybackSessionOver.IsLost(error)}";
}

/// <summary>
/// The server's answers to the player as JSON, the same for the generated types and for Bale's own: sorted, without what is
/// null, unknown or <see cref="LeftOut"/>.
/// </summary>
internal static class PlayerJson
{
    /// <summary>What the contract has but neither C# nor Rust reads, so that Bale's own types don't have it.</summary>
    internal static readonly HashSet<string> LeftOut =
    [
        "protocol_version",
        "playback_plan.bandwidth_limit", "playback_plan.expires_at", "playback_plan.media_transport", "playback_plan.protocol_version",
        "playback_plan.available_qualities.display_name", "playback_plan.available_qualities.height", "playback_plan.available_qualities.preserves_source",
        "playback_plan.degradation_warnings.message",
        "playback_plan.source.color_range", "playback_plan.source.dolby_vision_level", "playback_plan.source.dv_base_layer_proven",
        "playback_plan.source.dv_enhancement_layer", "playback_plan.source.video_copy_unsafe",
        "playback_plan.stream.header_refresh_url", "playback_plan.stream.parallel_range_url",
        "playback_plan.subtitle.embedded.container_track_id",
        "playback_plan.subtitle.inventory.container_track_id", "playback_plan.subtitle.inventory.hearing_impaired",
        "playback_plan.subtitle.inventory.hls_rendition", "playback_plan.subtitle.inventory.label",
        "playback_plan.subtitle.inventory.native_selectable", "playback_plan.subtitle.inventory.stored_subtitle_id",
        "playback_plan.subtitle.inventory.sync_key", "playback_plan.subtitle.inventory.unplayable",
        "playback_plan.timeline.seek_restoration",
        // The receipt's, and what the server offers.
        "history_id", "deliveries", "revision",
    ];

    public static JsonNode? Of(IParsable? generated) => Read(writer => writer.Server("answer", generated));
    public static JsonNode? Of(PlaybackDecision? decision) => Read(writer => writer.Record("answer", decision, BaleCoreApiJson.Default.PlaybackDecision!));
    public static JsonNode? Of(ServerPlaybackCapabilities? capabilities) =>
        Read(writer => writer.Record("answer", capabilities, BaleCoreApiJson.Default.ServerPlaybackCapabilities!));

    /// <summary>A plan as a native function gets it.</summary>
    public static JsonNode? Plan(Action<Utf8JsonWriter> write) => Read(write, "playback_plan.");

    private static JsonNode? Read(Action<Utf8JsonWriter> write, string path = "")
    {
        using var json = new MemoryStream();
        using (var writer = new Utf8JsonWriter(json))
        {
            writer.WriteStartObject();
            write(writer);
            writer.WriteEndObject();
        }
        return Tidy(JsonNode.Parse(Encoding.UTF8.GetString(json.ToArray()))!.AsObject().Single().Value, path);
    }

    private static JsonNode? Tidy(JsonNode? value, string path)
    {
        switch (value)
        {
            case JsonObject members:
                var tidy = new JsonObject();
                foreach (var (name, member) in members.OrderBy(member => member.Key, StringComparer.Ordinal))
                {
                    if (member is null || name == "unknown_field" || LeftOut.Contains(path + name)) continue;
                    // The player never sent a header that is no text.
                    if (path == "playback_plan.stream.headers." && member.GetValueKind() != JsonValueKind.String) continue;
                    // The set's names are written differently, and mean the same.
                    tidy[name] = path + name == "state" ? member.GetValue<string>().ToLowerInvariant() : Tidy(member, path + name + ".");
                }
                return tidy;
            case JsonArray entries:
                return new JsonArray(entries.Select(entry => Tidy(entry, path)).ToArray());
            default:
                return value?.DeepClone();
        }
    }
}
