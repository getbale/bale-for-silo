using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// The closed captions in the video itself (CEA-608; docs/closed-captions.md), for the debug server's commands. What is
/// found, what a pick does and what a remount keeps is Rust's (native/bale-core/src/player_subtitles/captions.rs); this is a
/// copy of how it stands.
/// </summary>
/// <param name="Channel">The channel that captions are read from: CC1 until the viewer picks another.</param>
/// <param name="Found">The channels that were found, CC1 in the lowest bit.</param>
/// <param name="Selected">They are on.</param>
public sealed record PlaybackClosedCaptions(uint Channel, uint Found, bool Selected)
{
    public static PlaybackClosedCaptions None { get; } = new(1, 0, false);

    /// <summary>The menu's track for CC<paramref name="channel"/>: -2 for CC1, then one down per channel.</summary>
    public static int TrackIndexOf(uint channel) =>
        BaleCorePlaybackClosedCaptions.bale_core_cc_track_index_of(channel, out var index) != 0
            ? index
            : throw new ArgumentOutOfRangeException(nameof(channel), channel, "CEA-608 has the channels CC1 to CC4.");
}
