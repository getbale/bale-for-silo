using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Playback;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// <c>POST /api/v2/playback/route-events</c> (silo-server apiv2 PlaybackRouteEventBody): a diagnostic event about one
/// plan of a playback attempt. Diagnostics never control playback; the server dedupes on (attempt, event_id).
/// </summary>
public sealed record PlaybackRouteEventV2(string InstallationId, string EventId, int ProtocolVersion, string PlaybackAttemptId,
    string Event, IReadOnlyDictionary<string, string> Diagnostics)
{
    public string? SessionId { get; init; }
    public string? PlanId { get; init; }
    public string? PlanAttemptId { get; init; }
    public string? PlanAttemptKey { get; init; }
    public IReadOnlyList<string>? AppliedQuirkIds { get; init; }
    public string? QuirkRegistryRevision { get; init; }
}

/// <summary>The server identity of one adopted plan, captured when it was adopted, for its <c>plan_summary</c>.</summary>
public sealed record PlanSummaryContext(string PlaybackAttemptId, string? SessionId, string? PlanId, string? PlanAttemptId,
    string? PlanAttemptKey, IReadOnlyList<string> ServerFeatures)
{
    public IReadOnlyList<string> AppliedQuirkIds { get; init; } = [];
    public string? QuirkRegistryRevision { get; init; }

    /// <summary>The identity of <paramref name="plan"/> as the page adopted it.</summary>
    public static PlanSummaryContext From(string playbackAttemptId, string? sessionId, PlaybackPlan plan,
        string planAttemptId, IReadOnlyList<string>? serverFeatures) =>
        new(playbackAttemptId, sessionId, plan.PlanId, planAttemptId, plan.PlanAttemptKey, serverFeatures ?? [])
        {
            AppliedQuirkIds = plan.AppliedQuirks?.Select(quirk => quirk.Id).OfType<string>().Where(id => id.Length > 0).Take(16).ToArray() ?? [],
            QuirkRegistryRevision = plan.AppliedQuirks?.Select(quirk => quirk.RegistryRevision).FirstOrDefault(revision => !string.IsNullOrEmpty(revision)),
        };
}

public static class PlaybackRouteEvents
{
    public const string PlanSummary = "plan_summary";

    /// <summary>
    /// The <c>plan_summary</c> route event for a plan that stopped being the playing plan (buffering-quality design,
    /// Telemetry; silo-apple planSummaryRouteEvent), or null when the server does not advertise
    /// <c>playback_plan_summary_v1</c> or the plan has no attempt identity.
    /// </summary>
    public static PlaybackRouteEventV2? ForPlanSummary(BufferingPlanSummary summary, PlanSummaryContext context, string installationId,
        string eventId)
    {
        if (!context.ServerFeatures.Contains(PlaybackProtocol.PlanSummaryFeature)
            || context.PlaybackAttemptId is not { Length: >= 8 and <= 128 }
            || string.IsNullOrWhiteSpace(installationId) || string.IsNullOrWhiteSpace(eventId)) return null;
        return new(installationId, eventId, PlaybackProtocol.Version, context.PlaybackAttemptId, PlanSummary,
            Diagnostics(summary))
        {
            SessionId = Bounded(context.SessionId),
            PlanId = Bounded(context.PlanId),
            PlanAttemptId = Bounded(context.PlanAttemptId),
            PlanAttemptKey = Bounded(context.PlanAttemptKey),
            AppliedQuirkIds = context.AppliedQuirkIds.Count > 0 ? context.AppliedQuirkIds : null,
            QuirkRegistryRevision = Bounded(context.QuirkRegistryRevision),
        };

        // The schema's maxLength; an id that does not fit is left out rather than refused.
        static string? Bounded(string? value) => value is { Length: > 0 and <= 128 } ? value : null;
    }

    /// <summary>
    /// The route event's diagnostics (design doc, Telemetry; silo-apple routeEventDiagnostics). Every value is a
    /// string; an unknown estimate, bitrate or throughput is left out rather than sent as zero.
    /// </summary>
    public static IReadOnlyDictionary<string, string> Diagnostics(BufferingPlanSummary summary)
    {
        var values = new SortedDictionary<string, string>(StringComparer.Ordinal)
        {
            ["played_ms"] = Text(Math.Max(0, summary.PlayedMs)),
            ["stall_count"] = Text(Math.Max(0, summary.StallCount)),
            ["stall_total_ms"] = Text(Math.Max(0, summary.StallTotalMs)),
            ["stall_longest_ms"] = Text(Math.Max(0, summary.StallLongestMs)),
            ["buffering_mode"] = BufferingQualityModes.Wire(summary.Mode),
            ["buffering_action"] = BufferingQualityWire.Action(summary.Action),
        };
        if (summary.DeliveredKbps is > 0 and var delivered) values["delivered_kbps"] = Text(delivered);
        if (summary.BandwidthEstimateKbps is > 0 and var estimate) values["bandwidth_estimate_kbps"] = Text(estimate);
        if (summary.ThroughputKbps is >= PlanThroughput.MinKbps and <= PlanThroughput.MaxKbps and var throughput)
            values["throughput_kbps"] = Text(throughput);
        return values;

        static string Text(long value) => value.ToString(CultureInfo.InvariantCulture);
    }

    internal static byte[] Serialize(PlaybackRouteEventV2 routeEvent) =>
        JsonSerializer.SerializeToUtf8Bytes(routeEvent, PlaybackRouteEventJson.Default.PlaybackRouteEventV2);
}

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull)]
[JsonSerializable(typeof(PlaybackRouteEventV2))]
internal sealed partial class PlaybackRouteEventJson : JsonSerializerContext;
