using System.Globalization;
using System.Text.RegularExpressions;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// What a title's page saved for a picked track when it was C#, kept for the tests that compare what the server gets
/// (TitleFeedTests.Writes.cs).
/// </summary>
internal static partial class ReferencePlaybackTrackChoices
{
    public static string OwnerId(ItemDetail detail) =>
        !string.IsNullOrWhiteSpace(detail.SeriesId) ? detail.SeriesId : detail.ContentId;

    public static AudioPreferenceUpdate Audio(FileVersion version, int ordinal)
    {
        var track = version.AudioTracks![ordinal];
        var signature = new AudioTrackSignature
        {
            Language = Clean(track.Language),
            Title = Clean(track.Title),
            EmbeddedTitle = Clean(track.EmbeddedTitle),
            Codec = Clean(track.Codec),
            Layout = Clean(track.Layout),
            Channels = track.Channels is > 0 ? track.Channels : null,
        };
        return new AudioPreferenceUpdate
        {
            AudioTrackIndex = ordinal,
            AudioLanguage = ServerLanguageTag(track.Language),
            TrackSignature = signature.Language is null && signature.Title is null && signature.EmbeddedTitle is null
                && signature.Codec is null && signature.Layout is null && signature.Channels is null ? null : signature,
        };
    }

    public static SubtitlePreferenceUpdate Subtitle(FileVersion version, int selectionIndex)
    {
        if (selectionIndex == -1) return SubtitleOff();

        var tracks = version.SubtitleTracks!;
        var ordinal = DetailLabels.PlaybackFormatting.CombinedSubtitleSelectionIndexes(tracks).IndexOf(selectionIndex);
        var track = tracks[ordinal];
        return new SubtitlePreferenceUpdate
        {
            SubtitleLanguage = ServerLanguageTag(track.Language) ?? string.Empty,
            SubtitleTrackIndex = selectionIndex,
            SubtitleMode = "always",
            TrackSignature = new SubtitleTrackSignature
            {
                Source = track.External == true ? "external" : "embedded",
                Language = Clean(track.Language),
                Codec = Clean(track.Codec),
                Label = Clean(track.Title),
                Forced = track.Forced == true,
                HearingImpaired = track.HearingImpaired == true || HearingImpairedTitle().IsMatch(track.Title ?? string.Empty),
            },
        };
    }

    public static SubtitlePreferenceUpdate SubtitleOff() =>
        new() { SubtitleLanguage = string.Empty, SubtitleTrackIndex = -1, SubtitleMode = "off" };

    private static string? ServerLanguageTag(string? language)
    {
        var value = Clean(language);
        if (value is null || value.Equals("und", StringComparison.OrdinalIgnoreCase)) return null;
        if (LanguageTag().IsMatch(value)) return value;
        return CultureInfo.GetCultures(CultureTypes.NeutralCultures)
            .FirstOrDefault(culture => culture.EnglishName.Equals(value, StringComparison.OrdinalIgnoreCase))?.Name;
    }

    private static string? Clean(string? text) => string.IsNullOrWhiteSpace(text) ? null : text.Trim();

    [GeneratedRegex("^[A-Za-z]{2,3}(?:[-_][0-9A-Za-z]{1,8})*$", RegexOptions.CultureInvariant)]
    private static partial Regex LanguageTag();

    [GeneratedRegex(@"(^|[^a-z0-9])(cc|sdh)([^a-z0-9]|$)|closed caption|hearing[ -]impaired", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex HearingImpairedTitle();
}
