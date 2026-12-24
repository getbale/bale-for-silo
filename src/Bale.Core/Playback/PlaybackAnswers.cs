using System.Text.Json.Serialization;
using Bale.Core.Connection;

// What the server answers the player besides its plans (PlaybackPlan.cs), as native/bale-core/src/playback_calls reads it. A
// field the server left out, or sent as something else, is null.
namespace Bale.Core.Playback;

/// <summary>What the server offers this profile's player. Bale's own claims are <see cref="DeviceCapabilities"/>.</summary>
public sealed class ServerPlaybackCapabilities
{
    public bool? Allowed { get; set; }
    public ServerPlaybackState? State { get; set; }
    public List<long?>? ProtocolVersions { get; set; }
    public List<string>? Features { get; set; }
    public string? InstallationId { get; set; }
    /// <summary>The speed test's address and conditions (<see cref="PlaybackClient.Schedule"/>).</summary>
    public string? BandwidthProbeUrl { get; set; }
    public bool? BandwidthProbeAutomatic { get; set; }
    public long? BandwidthProbeTargetKbps { get; set; }
    public long? BandwidthProbeMaxAgeSeconds { get; set; }
}

/// <summary>Whether the server has a player's side at all, not how it is doing.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<ServerPlaybackState>))]
public enum ServerPlaybackState
{
    Available,
    Disabled,
    [JsonStringEnumMemberName("not_configured")] NotConfigured,
    Unsupported,
}

/// <summary>The server's receipt for a progress report or a stop.</summary>
public sealed class PlaybackMutation
{
    public string? Outcome { get; set; }
    public string? StopId { get; set; }
    public PlaybackAccepted? Accepted { get; set; }
}

/// <summary>The report that counts, which may be a later one than the one it answers.</summary>
public sealed class PlaybackAccepted
{
    public long? Sequence { get; set; }
    public double? Position { get; set; }
    public bool? IsPaused { get; set; }
}

/// <summary>The call <c>playback.speed_test</c> (playback_calls/connection.rs).</summary>
/// <param name="Report">What was measured; null when the server is too busy for a test.</param>
/// <param name="RetryAfterMs">How long the server then wants to be left alone, if it says so.</param>
internal sealed record SpeedTestAnswer(SpeedTestReport? Report, long? RetryAfterMs);

/// <summary>What a speed test measured (speed_test.rs).</summary>
/// <param name="Result">Null: the test measured nothing.</param>
/// <param name="WindowKbps">The rate of each stretch of the download, for the log.</param>
internal sealed record SpeedTestReport(ConnectionSpeedResult? Result, long[] WindowKbps);
