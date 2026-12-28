using System.Globalization;
using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>The outcome of one speed test: a result, nothing measured, or a 429 hold.</summary>
public sealed record ConnectionSpeedTestOutcome(ConnectionSpeedResult? Result, TimeSpan? RetryAfter = null)
{
    /// <summary>Diagnostics: kbps per 500 ms window of the test, window 0 first.</summary>
    public IReadOnlyList<long> WindowKbps { get; init; } = [];
}

/// <summary>
/// What the player knows about this server's speed test on the current connection. In the app it follows Rust, which reads and tests
/// the connection (native/bale-core/src/connection_speed.rs); each start reads the schedule anew.
/// </summary>
public sealed class ConnectionSpeedState
{
    private readonly Lock _gate = new();
    private ConnectionSpeedSchedule? _schedule;
    private ConnectionStateV2? _connection;
    private (DateTimeOffset? HeldUntil, string LastTest) _tests = (null, "none");

    public ConnectionSpeedSchedule? Schedule { get { lock (_gate) return _schedule; } }
    public ConnectionStateV2? Connection { get { lock (_gate) return _connection; } }
    /// <summary>For the debug server: until when the server wants no test, and what came of the last one.</summary>
    public (DateTimeOffset? HeldUntil, string LastTest) Tests { get { lock (_gate) return _tests; } }
    /// <summary>On a metered link no estimate is sent and no automatic test runs.</summary>
    public bool Metered { get; set; }
    /// <summary>
    /// Whether starts declare buffering_quality_v1 and send the estimate. On by default because the
    /// console measures accurately. This switch keeps a bad measurement off playback.
    /// </summary>
    public bool EstimatesEnabled { get; set; } = true;
    /// <summary>
    /// Debugging only: starts and replans send no estimate and <c>learned_limit: ignore</c>, so no reading or limit of
    /// this connection makes the server transcode.
    /// </summary>
    public bool IgnoreLimits { get; set; }

    internal void Update(ConnectionSpeedSchedule? schedule, ConnectionStateV2? connection)
    {
        lock (_gate)
        {
            _schedule = schedule;
            if (connection is not null) _connection = connection;
        }
    }

    /// <summary>Takes what Rust knows, all of it (window/host.rs's <c>Ask::Connection</c>).</summary>
    public void Follow(JsonElement known)
    {
        var schedule = known.GetProperty("schedule");
        var state = known.GetProperty("state");
        var held = known.GetProperty("held_until");
        var test = known.GetProperty("last_test").GetString();
        lock (_gate)
        {
            _schedule = schedule.ValueKind == JsonValueKind.Null ? null : ReadSchedule(schedule);
            _connection = state.ValueKind == JsonValueKind.Null ? null : state.Deserialize(ConnectionSpeedJson.Default.ConnectionStateV2);
            _tests = (held.ValueKind == JsonValueKind.Null ? null : DateTimeOffset.UnixEpoch.AddTicks(held.GetInt64()),
                string.IsNullOrEmpty(test) ? "none" : test);
        }
        Metered = known.GetProperty("is_metered").GetBoolean();
    }

    private static ConnectionSpeedSchedule ReadSchedule(JsonElement schedule)
    {
        var target = schedule.GetProperty("target_kbps");
        return new(new Uri(schedule.GetProperty("probe").GetString()!), target.ValueKind == JsonValueKind.Null ? null : target.GetInt32(),
            schedule.GetProperty("is_automatic").GetBoolean(), TimeSpan.FromSeconds(schedule.GetProperty("max_age_seconds").GetInt64()));
    }

    /// <summary>The estimate a playback start sends, or null (unknown, stale, metered).</summary>
    public int? StartEstimate(DateTimeOffset now) => Metered ? null : ConnectionSpeedPolicy.Estimate(Connection, Schedule, now);
}

public sealed partial class PlaybackClient
{
    /// <summary>The speed-test state for this server; starts read the estimate.</summary>
    public ConnectionSpeedState Speed { get; } = new();

    /// <summary>
    /// The capability response's schedule, or null without connection_speed_v1. The probe must be on this
    /// server's origin: the authenticated client never sends credentials to another host.
    /// </summary>
    public ConnectionSpeedSchedule? Schedule(ServerPlaybackCapabilities capabilities)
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
        // Any refusal means that there is no state to show, not that the read failed.
        var state = await _native.CallAsync("playback.connection", ConnectionSpeedJson.Default.ConnectionStateV2, cancellationToken,
            profile: scope.Request, refused: _ => null).ConfigureAwait(false);
        scope.Request.CheckCurrent();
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
        var quick = mode == ConnectionSpeedTestMode.Quick;
        var probe = WithSize(schedule.ProbeUrl, quick ? ConnectionSpeedMeter.QuickBytes : ConnectionSpeedMeter.AccurateBytes);
        try
        {
            // The bytes are counted as they arrive and never reach .NET; the answer is the reading.
            var answer = await _native.CallAsync("playback.speed_test", BaleCoreApiJson.Default.SpeedTestAnswer, cancellationToken, arguments =>
            {
                arguments.WriteString("address", NativeAddress.Of(probe));
                arguments.WriteBoolean("quick", quick);
                if (quick && schedule.TargetKbps is { } target) arguments.WriteNumber("target_kbps", target);
            }, scope.Request, refused: _ => null).ConfigureAwait(false);
            if (answer is null) return new(null);
            if (answer.Report is { } report) return new(report.Result) { WindowKbps = report.WindowKbps };
            // A 429 holds the next test. As .NET reads the header, more seconds than an int holds are none.
            return new(null, answer.RetryAfterMs is { } wait and <= int.MaxValue * 1000L
                ? TimeSpan.FromMilliseconds(Math.Max(wait, 1000)) : ConnectionSpeed.DefaultRetryAfter);
        }
        catch (Exception ex) when (ex is HttpRequestException or IOException or JsonException
            or OperationCanceledException && !cancellationToken.IsCancellationRequested)
        {
            return new(null);
        }
    }

    private static Uri WithSize(Uri probe, long size)
    {
        var builder = new UriBuilder(probe);
        var query = builder.Query.TrimStart('?');
        var parts = query.Split('&', StringSplitOptions.RemoveEmptyEntries).Where(part => !part.StartsWith("size=", StringComparison.Ordinal));
        builder.Query = string.Join('&', parts.Append("size=" + size.ToString(CultureInfo.InvariantCulture)));
        return builder.Uri;
    }
}
