using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>
/// The details line under a landing's title block (ui-spec B.1): "&lt;credit&gt; · &lt;channels&gt; · HD|4K". Its card overlay
/// gives the resolution and the channels, never the audio language or the subtitles, which a title's own page adds
/// (native/bale-core/src/formatting/summary.rs). A part that isn't known is left out, and codec names never appear here:
/// they stay in the selectors and badges.
/// </summary>
public static class DetailsLine
{
    /// <summary>Each argument is null (or blank) when the card doesn't know it. Rust reads the last two (formatting/version_labels.rs).</summary>
    public static string Landing(string? credit, string? resolution, string? audioChannels)
    {
        if (string.IsNullOrWhiteSpace(resolution) && string.IsNullOrWhiteSpace(audioChannels)) return LayoutV2Editorial.Join(credit);
        var parts = BaleCoreNative.Call("formatting.landing_parts", writer =>
        {
            writer.Text("resolution", resolution);
            writer.Text("audio_channels", audioChannels);
        }, BaleCoreJson.Default.LandingPartsDto);
        return LayoutV2Editorial.Join(credit, parts.Audio, parts.Quality);
    }
}

internal sealed record LandingPartsDto(string? Audio, string? Quality);
