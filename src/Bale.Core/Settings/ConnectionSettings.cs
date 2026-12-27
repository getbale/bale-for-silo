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
}
