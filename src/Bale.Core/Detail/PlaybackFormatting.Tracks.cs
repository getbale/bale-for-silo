using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Detail;

// Implemented in Rust (native/bale-core/src/formatting/track_labels.rs).
public static partial class PlaybackFormatting
{
    /// <summary>Audio selections are ordinals into audio_tracks, not stream indexes (TvPlaybackFormatting.kt).</summary>
    public static string AudioValueLabel(FileVersion? version, int? selectedAudioTrackIndex = null,
        int? automaticAudioTrackOrdinal = null) =>
        BaleCoreDetailLabels.AudioValue(version, selectedAudioTrackIndex, automaticAudioTrackOrdinal).Label;

    public static string? ResolvedAudioLanguage(FileVersion? version, int? selectedAudioTrackIndex = null,
        int? automaticAudioTrackOrdinal = null) =>
        BaleCoreDetailLabels.AudioValue(version, selectedAudioTrackIndex, automaticAudioTrackOrdinal).Ordinal is { } ordinal
            ? version!.AudioTracks![ordinal].Language : null;

    /// <summary>
    /// Null = Auto, -1 = Off; other subtitle selections use the combined external-first index space,
    /// never the catalog position or the raw stream index (TvPlaybackFormatting.kt).
    /// </summary>
    public static string SubtitleValueLabel(FileVersion? version, int? selectedSubtitleTrackIndex = null,
        SubtitleAutoContext? autoContext = null) =>
        BaleCoreDetailLabels.SubtitleValue(version, selectedSubtitleTrackIndex, autoContext);

    /// <summary>
    /// The Auto half of TvPlaybackFormatting.subtitleLaunchSelection: the preview's combined index, -1 when
    /// the preview is "None", null when there is no Auto context to preview with.
    /// </summary>
    public static int? SubtitleLaunchIndex(FileVersion? version, SubtitleAutoContext? autoContext) =>
        autoContext is null ? null : BaleCoreDetailLabels.AutoSubtitle(version?.SubtitleTracks ?? [], autoContext)?.Index ?? -1;

    /// <summary>Each track's selection index: the external tracks first, then the embedded ones.</summary>
    public static List<int> CombinedSubtitleSelectionIndexes(IReadOnlyList<VersionSubtitleTrack> tracks) =>
        tracks.Count == 0 ? [] : [.. BaleCoreDetailLabels.CombinedSubtitleIndexes(tracks)];
}
