namespace Bale.Core.Playback;

/// <summary>
/// A local audio pick into Dolby (AC-3/E-AC-3) on the system Dolby decoder reopens the same plan at the current position
/// instead of a Media Foundation stream switch: the system decoder's output-format change makes MF pause and restart the
/// source at the same position endlessly (console, 2026-12-10; with FFmpeg decoding Dolby the same switch is clean).
/// Switches out of Dolby and fed switches stay as they are. Dolby -> Dolby the feed refused also reopens (untested which
/// is safe; the reopen is), so the playing codec does not decide; release feeds Dolby -> Dolby (bale_dolby_uniform_type).
/// </summary>
public static class PlaybackDolbyReopen
{
    public static bool IsDolby(string? codec) =>
        string.Equals(codec, "ac3", StringComparison.OrdinalIgnoreCase)
        || IsEac3(codec);

    public static bool IsEac3(string? codec) => string.Equals(codec, "eac3", StringComparison.OrdinalIgnoreCase);

    public static bool ShouldReopen(string? targetCodec, bool systemDolby, bool fed) =>
        ShouldReopen(targetCodec, systemDolby ? DolbyDecoderRoute.System : DolbyDecoderRoute.FFmpeg, fed, hasEac3: false);

    /// <param name="targetCodec">The picked track's codec (FFmpeg name).</param>
    /// <param name="route">The Dolby decoder policy set when the file opened.</param>
    /// <param name="fed">The wrapper's feed switch took the pick.</param>
    /// <param name="hasEac3">The mounted file has an E-AC-3 track and could therefore use the system decoder for Atmos.</param>
    public static bool ShouldReopen(string? targetCodec, DolbyDecoderRoute route, bool fed, bool hasEac3) =>
        !fed && IsDolby(targetCodec)
        && (route == DolbyDecoderRoute.System || route == DolbyDecoderRoute.SystemForAtmos && hasEac3);
}
