// The C# originals, before the Rust port (docs/rust-port.md slice 26), for differential tests only.
using Bale.Core.Api.Models;
using Bale.Core.Detail;

namespace Bale.Core.Tests.Reference.DetailLabels;

/// <summary>The subtitle a start on Auto sends, and what Auto goes by.</summary>
internal static class PlaybackSummaryValues
{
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
        if (playbackDetail is null) return null;
        selectedFileId = playbackDetail.Versions.Any(version => version.FileId == selectedFileId) ? selectedFileId : null;
        var version = PlaybackFormatting.SelectDisplayVersion(playbackDetail, selectedFileId, selectedEditionId, preferredQuality);
        if (version is null) return null;
        return PlaybackFormatting.SubtitleLaunchIndex(version, AutoContext(playbackDetail, version, selectedAudioTrackIndex,
            automaticAudioResolutionKnown, automaticAudioTrackOrdinal, subtitleAutoContext));
    }

    private static SubtitleAutoContext? AutoContext(ItemDetail playbackDetail, FileVersion version, int? selectedAudioTrackIndex,
        bool automaticAudioResolutionKnown, int? automaticAudioTrackOrdinal, SubtitleAutoContext? subtitleAutoContext) =>
        selectedAudioTrackIndex is null && !automaticAudioResolutionKnown ? null : new SubtitleAutoContext(
            NonBlank(playbackDetail.EffectiveSubtitleLanguage) ?? subtitleAutoContext?.PreferredLanguage,
            NonBlank(playbackDetail.EffectiveSubtitleMode) ?? subtitleAutoContext?.Mode,
            playbackDetail.EffectiveShowForcedSubtitles ?? subtitleAutoContext?.ShowForced ?? false,
            PlaybackFormatting.ResolvedAudioLanguage(version, selectedAudioTrackIndex, automaticAudioTrackOrdinal),
            playbackDetail.EffectiveSubtitleTrackSignature ?? subtitleAutoContext?.TrackSignature);

    private static string? NonBlank(string? value) => string.IsNullOrWhiteSpace(value) ? null : value;
}

/// <summary>
/// The details line under a hero's title block, one format on every page with the info box (ui-spec B.1):
/// "&lt;credit&gt; · &lt;audio language&gt; &lt;channels&gt; · Subtitles off|&lt;language&gt; · HD|4K". A part the page doesn't
/// know is left out, and codec names never appear here: they stay in the selectors and badges.
/// </summary>
internal static class DetailsLine
{
    /// <summary>Each argument is a display part, or null (or blank) when the page doesn't know it.</summary>
    public static string Format(string? credit, string? audio, string? subtitles, string? quality) =>
        LayoutV2Editorial.Join(credit, audio, IsKnown(subtitles) ? "Subtitles " + subtitles : null, quality);

    /// <summary>"Spanish 5.1": the audio language and channels that are known, else null.</summary>
    public static string? Audio(string? language, string? channels)
    {
        var parts = new[] { language, channels }.Where(IsKnown).ToArray();
        return parts.Length > 0 ? string.Join(" ", parts) : null;
    }

    /// <summary>
    /// A landing's line. Its card overlay gives the resolution and the channels, never the audio language or the
    /// subtitles, so only the channels and the quality can appear.
    /// </summary>
    public static string Landing(string? credit, string? resolution, string? audioChannels) => Format(credit,
        Audio(null, PlaybackFormatting.CompactLayout(audioChannels, channels: null, includeAtmos: false)),
        subtitles: null,
        quality: IsKnown(resolution) ? LayoutV2Editorial.QualityForHeight(PlaybackFormatting.ResolutionRank(resolution)) : null);

    private static bool IsKnown(string? part) => !string.IsNullOrWhiteSpace(part);
}

internal static class LayoutV2Editorial
{
    /// <summary>"HD" from 720 lines, "4K" from 2160; null below that.</summary>
    public static string? QualityForHeight(long height) => height switch { >= 2160 => "4K", >= 720 => "HD", _ => null };

    public static string Join(params string?[] parts) => string.Join(" · ", parts.Where(part => !string.IsNullOrWhiteSpace(part)));
}
