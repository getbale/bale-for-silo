namespace Bale.Core.Detail;

/// <summary>
/// The tracks a start sends (DetailPage.Player.cs, TvItemDetailScreen.kt subtitleLaunchSelection): the page's own picks, and
/// for a subtitle on Auto the one its value shows, from the series' saved choice first and the profile's subtitle settings
/// after. A V3 start without a subtitle index means Off, so leaving it unresolved dropped a saved subtitle preference on
/// every Up Next advance. Audio on Auto stays omitted: the server resolves an omitted audio track from the saved preference.
/// </summary>
public static class PlaybackLaunchTracks
{
    /// <summary>A start no Detail page chose the tracks of (Up Next's next episode, Continue Watching).</summary>
    public static PlaybackSelection ForAuto(ItemDetail detail, string? preferredAudioLanguage,
        ClientAudioCapabilities? capabilities, SubtitleAutoContext? profileSubtitles) =>
        For(detail, PlaybackSelection.Auto, preferredAudioLanguage, capabilities, profileSubtitles);

    /// <param name="selection">What the page picked for this title.</param>
    /// <param name="pendingAudio">The page's audio pick for the series that the server hasn't answered with yet.</param>
    public static PlaybackSelection For(ItemDetail detail, PlaybackSelection selection, string? preferredAudioLanguage,
        ClientAudioCapabilities? capabilities, SubtitleAutoContext? profileSubtitles, PendingSeriesAudioChoice? pendingAudio = null)
    {
        var version = PlaybackFormatting.SelectDisplayVersion(detail, selection);
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, preferredAudioLanguage, capabilities, pendingAudio);
        return selection with
        {
            SubtitleIndex = PlaybackSummaryValues.SubtitleLaunchIndex(detail, selection.FileId, selection.AudioIndex,
                selection.SubtitleIndex, automaticAudioResolutionKnown: capabilities is not null,
                automaticAudioTrackOrdinal: automaticAudio, subtitleAutoContext: profileSubtitles,
                selectedEditionId: selection.EditionId),
        };
    }
}
