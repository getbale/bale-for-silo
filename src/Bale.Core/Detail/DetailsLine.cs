using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>
/// The details line under a hero's title block, one format on every page with the info box (ui-spec B.1):
/// "&lt;credit&gt; · &lt;audio language&gt; &lt;channels&gt; · Subtitles off|&lt;language&gt; · HD|4K". A part the page doesn't
/// know is left out, and codec names never appear here: they stay in the selectors and badges.
/// </summary>
public static class DetailsLine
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
    /// subtitles, so only the channels and the quality can appear. Rust reads both (native/bale-core/src/formatting/version_labels.rs).
    /// </summary>
    public static string Landing(string? credit, string? resolution, string? audioChannels)
    {
        if (!IsKnown(resolution) && !IsKnown(audioChannels)) return Format(credit, null, null, null);
        var parts = BaleCoreDetailLabels.Landing(resolution, audioChannels);
        return Format(credit, parts.Audio, subtitles: null, parts.Quality);
    }

    private static bool IsKnown(string? part) => !string.IsNullOrWhiteSpace(part);
}
