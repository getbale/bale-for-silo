namespace Bale.Core.Tests;

internal static class PlaybackMediaTestSupport
{
    public static byte[] Data { get; } = Enumerable.Range(0, 3 * 1024 * 1024).Select(i => (byte)(i % 251)).ToArray();

    public static PlaybackPlan Plan(string? url = "/api/v2/stream/session/file.mp4") => new()
    {
        Stream = new StreamV3 { Url = url, MimeType = "video/mp4", Container = "mp4", Protocol = "http" },
        Source = new PlaybackSource { DurationSeconds = 1800 },
        Delivery = "original_http",
        Timeline = new TimelineV3 { SourceStartSeconds = 120, PlayerStartSeconds = 0, TimelineOffsetSeconds = 120 },
    };
}
