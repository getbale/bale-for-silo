namespace Bale.Core.Playback;

/// <summary>
/// Silo's <c>server_remux_progressive</c> delivery: the server copies the source into one fragmented
/// MP4 response that starts at the plan's resolved keyframe origin and only moves forward
/// (silo-server docs/playback-api.md "Delivery", docs/architecture/playback-protocol-v3.md §4, §6.2).
/// It has no byte ranges, so every seek and every reconnect is a <c>seek_reanchor</c> replan whose
/// new URL starts at the target time. Bale mounts it through FFmpeg's non-seekable input.
/// </summary>
public static class PlaybackProgressive
{
    public const string Delivery = "server_remux_progressive";

    public static bool IsProgressive(PlaybackPlan? plan) =>
        string.Equals(plan?.Delivery, Delivery, StringComparison.OrdinalIgnoreCase);
}
