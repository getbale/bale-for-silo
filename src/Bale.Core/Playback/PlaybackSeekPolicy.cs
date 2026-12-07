using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>Pure seek decisions for the page, evaluated on snapshots from its current mount.</summary>
public static class PlaybackSeekPolicy
{
    public static bool IsValidRequest(double seconds, double? duration) =>
        BaleCorePlaybackSeek.bale_core_seek_valid_request(seconds, new(duration), BaleCorePlaybackSeek.TimeSpanLimit) != 0;

    public static bool NeedsNativeSeek(double position, double target) =>
        BaleCorePlaybackSeek.bale_core_seek_needs_native_seek(position, target) != 0;
}
