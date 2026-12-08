using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Settings;

/// <summary>What became of the last Test speed (silo-android ConnectionSpeedMessage).</summary>
public enum ConnectionSpeedNoticeKind
{
    /// <summary>HTTP 429: "Try again in N seconds", counting down until the wait ends.</summary>
    TryAgain,
    /// <summary>Media was playing or loading.</summary>
    StopPlayback,
    /// <summary>The test ran and measured nothing.</summary>
    Failed,
    /// <summary>The test measured, but the server did not store the result: the row keeps the server's reading.</summary>
    NotSaved,
}

/// <summary>The answer to the last Test speed, shown under the row until the next test or read.</summary>
public sealed record ConnectionSpeedNotice(ConnectionSpeedNoticeKind Kind, DateTimeOffset? RetryUntil = null)
{
    /// <summary>
    /// The notice for one Test speed: media active, nothing measured (no schedule, a failed or cancelled
    /// transfer), a 429, or a result the server did not keep. A kept result needs no notice: the row shows it.
    /// </summary>
    public static ConnectionSpeedNotice? ForTest(bool mediaActive, ConnectionSpeedTestOutcome? outcome, ConnectionSpeedReport? report,
        DateTimeOffset now) =>
        BaleCoreConnection.NoticeForTest(mediaActive, outcome, report, now);

    /// <summary>The line under the row; null once a 429's wait has passed (the notice then hides).</summary>
    public string? Text(DateTimeOffset now) => BaleCoreConnection.NoticeText(Kind, RetryUntil, now);
}

/// <summary>
/// Settings → Playback's Streaming and Connection groups as the Android TV app draws them
/// (TvSettingsScreen.kt "Streaming", TvConnectionSettings.kt; the buffering-quality design's
/// "Reporting and display"). Null lines and false flags hide their rows.
/// </summary>
/// <param name="ModeShown">The server defines <c>playback.buffering_quality_mode</c>: the mode row and its footer.</param>
/// <param name="ModeValue">The row's value: the effective mode's label.</param>
/// <param name="LearnedLimit">"Limited to 44 Mbps after buffering on Oct 17"; null without a limit or in Never.</param>
/// <param name="ConnectionShown">The server measures speed (connection_speed_v1 with a usable probe).</param>
/// <param name="Skipped">A metered link: an info row and the skipped note replace the speed, Test speed and the budget.</param>
/// <param name="TestValue">"Test speed", or "Testing…" while a test runs.</param>
/// <param name="SpeedLine">"48 Mbps · measured 3 minutes ago on Wi-Fi" or "Not measured yet".</param>
/// <param name="Notice">The last Test speed's answer.</param>
/// <param name="Budget">"Auto plays videos up to 35 Mbps without converting them."</param>
public sealed record ConnectionSettingsView(bool ModeShown, string ModeValue, string? LearnedLimit, bool ConnectionShown, bool Skipped,
    string TestValue, string? SpeedLine, string? Notice, string? Budget)
{
    /// <summary>The Streaming group has a row to show.</summary>
    public bool StreamingShown => ModeShown || LearnedLimit is not null;
}

public static class ConnectionSettings
{
    public const string StreamingTitle = "STREAMING";
    public const string ConnectionTitle = "CONNECTION";
    public const string SpeedLabel = "Connection speed";
    public const string Test = "Test speed";
    public const string Testing = "Testing…";
    public const string Reset = "Reset";
    public const string ResetFailed = "Couldn’t reset the limit. Try again.";
    public const string SkippedMetered = "Speed tests are skipped on metered networks.";
    public const string NotMeasured = "Not measured yet";
    /// <summary>The first option of the mode picker: clears this device's value (settings_useProfile).</summary>
    public const string UseProfileSetting = "Use profile setting";

    /// <summary>
    /// Builds both groups. <paramref name="connection"/> is the last <c>GET /playback/connection</c>;
    /// <paramref name="offered"/> whether the server offers the speed test; times show in <paramref name="zone"/>.
    /// </summary>
    public static ConnectionSettingsView Build(BufferingQualitySetting mode, ConnectionStateV2? connection, bool offered, bool metered,
        bool testing, ConnectionSpeedNotice? notice, DateTimeOffset now, TimeZoneInfo zone) =>
        BaleCoreConnection.BuildConnectionSettings(mode, connection, offered, metered, testing, notice, now, zone);

    /// <summary>
    /// The latest speed test, else the server's playback sample as a lower bound, else "Not measured yet"
    /// (connectionSpeedLabel). A server time ahead of this clock counts as just now.
    /// </summary>
    public static string SpeedLine(ConnectionStateV2? connection, DateTimeOffset now) =>
        BaleCoreConnection.SpeedLine(connection, now);

    /// <summary>"Limited to 44 Mbps after buffering on Oct 17", the day in this device's time zone.</summary>
    public static string LearnedLimitLabel(ConnectionLearnedLimitV2 limit, TimeZoneInfo zone) =>
        BaleCoreConnection.LearnedLimitLabel(limit, zone);

    /// <summary>"just now" under a minute, then whole minutes, hours and days, rounded down; null for an unknown time.</summary>
    public static string? Age(DateTimeOffset measuredAt, DateTimeOffset now) =>
        BaleCoreConnection.Age(measuredAt, now);

    /// <summary>The network a probe ran on: "Wi-Fi", "Ethernet", "cellular", else "this connection".</summary>
    public static string Transport(string? transport) => BaleCoreConnection.Transport(transport);

    internal static string Count(int count, string one, string other) => BaleCoreConnection.Count(count, one, other);
}
