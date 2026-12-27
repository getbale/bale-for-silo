using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// The closed captions in the video itself (CEA-608; docs/closed-captions.md), as the player's menus show them: a row for each
/// channel that was found. What is found, what a pick does and what a remount keeps is Rust's
/// (native/bale-core/src/player_subtitles/captions.rs); this is a copy of how it stands.
/// </summary>
/// <param name="Channel">The channel that captions are read from: CC1 until the viewer picks another.</param>
/// <param name="Found">The channels that were found, CC1 in the lowest bit.</param>
/// <param name="Selected">They are on.</param>
public sealed record PlaybackClosedCaptions(uint Channel, uint Found, bool Selected)
{
    /// <summary>The CC1 row's title while it is the only CC row, and the Subtitles pill's value while it is on.</summary>
    public const string Title = "CC";

    /// <summary>CEA-608's caption channels: CC1 to CC4.</summary>
    private const uint Channels = 4;

    public static PlaybackClosedCaptions None { get; } = new(1, 0, false);

    /// <summary>Whether a track of the subtitle menu is a channel of closed captions. The server knows no such track.</summary>
    public static bool IsRow(int trackIndex) => BaleCorePlaybackClosedCaptions.bale_core_cc_channel_of(trackIndex, out _) != 0;

    /// <summary>The menu's track for CC<paramref name="channel"/>: -2 for CC1, then one down per channel.</summary>
    public static int TrackIndexOf(uint channel) =>
        BaleCorePlaybackClosedCaptions.bale_core_cc_track_index_of(channel, out var index) != 0
            ? index
            : throw new ArgumentOutOfRangeException(nameof(channel), channel, "CEA-608 has the channels CC1 to CC4.");

    /// <summary>
    /// The player's subtitle list (Off and the catalog's tracks), and after it a row per channel, in channel order. A picked
    /// channel has one even if it wasn't found, and while captions are on its row is the only checked one.
    /// </summary>
    public IReadOnlyList<PlaybackSelectorOption> WithEntries(IReadOnlyList<PlaybackSelectorOption> options)
    {
        ArgumentNullException.ThrowIfNull(options);
        var state = new NativeClosedCaptionsState { Channel = Channel, Found = Found, Selected = (byte)(Selected ? 1 : 0) };
        var listed = BaleCorePlaybackClosedCaptions.bale_core_cc_state_listed(in state);
        if (listed == 0) return options;
        var rows = Selected ? options.Select(option => option.IsSelected ? option with { IsSelected = false } : option) : options;
        var entries = Enumerable.Range(1, (int)Channels).Select(channel => (uint)channel)
            .Where(channel => (listed & (1u << (int)(channel - 1))) != 0)
            .Select(channel => new PlaybackSelectorOption(TitleOf(state, channel), string.Empty, Selected && channel == Channel,
                TrackIndex: TrackIndexOf(channel)));
        return [.. rows, .. entries];
    }

    /// <summary>"CC" while CC1 is the only row, as Android TV names its one track, else "CC1" to "CC4".</summary>
    private static string TitleOf(in NativeClosedCaptionsState state, uint channel) =>
        BaleCorePlaybackClosedCaptions.bale_core_cc_state_uses_short_title(in state, channel) != 0 ? Title : $"CC{channel}";
}
