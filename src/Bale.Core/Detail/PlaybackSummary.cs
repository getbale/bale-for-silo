using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>The three values in TvDetailPlaybackSelectionSummary; null renders a skeleton, not an empty label.</summary>
/// <remarks>Implemented in Rust (native/bale-core/src/formatting/summary.rs): one call for the page's values, one for a start.</remarks>
public sealed record PlaybackSummaryValues(string? Version, string? Audio, string? Subtitles)
{
    public static PlaybackSummaryValues Empty { get; } = new(null, null, null);

    // The details line's parts for the selection (DetailsLine); null when the page doesn't know one.
    internal string? EditorialAudio { get; init; }
    internal string? EditorialSubtitles { get; init; }
    internal string? EditorialQuality { get; init; }

    public static PlaybackSummaryValues For(ItemDetail? playbackDetail, string? selectedFileId = null,
        int? selectedAudioTrackIndex = null, int? selectedSubtitleTrackIndex = null, string? preferredQuality = null,
        bool automaticAudioResolutionKnown = false, int? automaticAudioTrackOrdinal = null,
        SubtitleAutoContext? subtitleAutoContext = null, string? selectedEditionId = null)
    {
        if (playbackDetail is null || playbackDetail.Versions.Count == 0) return Empty;
        return BaleCoreDetailLabels.Summary(new(playbackDetail, selectedFileId, selectedEditionId, selectedAudioTrackIndex,
            selectedSubtitleTrackIndex, preferredQuality, automaticAudioResolutionKnown, automaticAudioTrackOrdinal,
            subtitleAutoContext)) is { } values
            ? new PlaybackSummaryValues(values.Version, values.Audio, values.Subtitles)
            {
                EditorialAudio = values.EditorialAudio,
                EditorialSubtitles = values.EditorialSubtitles,
                EditorialQuality = values.EditorialQuality,
            }
            : Empty;
    }

    /// <summary>
    /// TvItemDetailScreen.kt's subtitleLaunchSelection: exactly what the Subtitles value is showing, built
    /// from the same version and Auto context, ready for the start request. A V3 start without a subtitle
    /// index means Off, so Auto must send its own preview (or -1 for "Auto · None"). Null only when the
    /// value cannot say yet (unknown audio resolution or no version).
    /// </summary>
    public static int? SubtitleLaunchIndex(ItemDetail? playbackDetail, string? selectedFileId = null,
        int? selectedAudioTrackIndex = null, int? selectedSubtitleTrackIndex = null, string? preferredQuality = null,
        bool automaticAudioResolutionKnown = false, int? automaticAudioTrackOrdinal = null,
        SubtitleAutoContext? subtitleAutoContext = null, string? selectedEditionId = null)
    {
        if (selectedSubtitleTrackIndex is not null) return selectedSubtitleTrackIndex;
        if (playbackDetail is null || playbackDetail.Versions.Count == 0) return null;
        return BaleCoreDetailLabels.SubtitleLaunchIndex(new(playbackDetail, selectedFileId, selectedEditionId, selectedAudioTrackIndex,
            SubtitleIndex: null, preferredQuality, automaticAudioResolutionKnown, automaticAudioTrackOrdinal, subtitleAutoContext));
    }
}

/// <summary>
/// Presentation retention from TvItemDetailScreen.kt. Series/seasons use only the identity-checked
/// Play episode's detail; the last settled values remain visible while that target or its rail loads.
/// </summary>
public sealed class PlaybackSummaryState
{
    private string? _contentId;
    private PlaybackSummaryValues? _previous;

    public PlaybackSummaryValues Update(ItemDetail detail, string? nextUpTargetId = null,
        ItemDetail? nextUpPlaybackDetail = null, bool transitioning = false,
        string? selectedFileId = null, int? selectedAudioTrackIndex = null, int? selectedSubtitleTrackIndex = null,
        bool automaticAudioResolutionKnown = false, int? automaticAudioTrackOrdinal = null,
        SubtitleAutoContext? subtitleAutoContext = null, string? selectedEditionId = null)
    {
        if (_contentId != detail.ContentId)
        {
            _contentId = detail.ContentId;
            _previous = null;
        }

        var playbackDetail = detail.PlaysEpisodes
            ? nextUpTargetId is not null && nextUpPlaybackDetail?.ContentId == nextUpTargetId ? nextUpPlaybackDetail : null
            : detail;
        var resolved = PlaybackSummaryValues.For(playbackDetail, selectedFileId, selectedAudioTrackIndex, selectedSubtitleTrackIndex,
            automaticAudioResolutionKnown: automaticAudioResolutionKnown, automaticAudioTrackOrdinal: automaticAudioTrackOrdinal,
            subtitleAutoContext: subtitleAutoContext, selectedEditionId: selectedEditionId);
        if (detail.PlaysEpisodes && transitioning) return _previous ?? resolved;
        _previous = resolved;
        return resolved;
    }
}
