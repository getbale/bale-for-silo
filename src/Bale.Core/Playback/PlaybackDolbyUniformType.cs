namespace Bale.Core.Playback;

/// <summary>
/// The wrapper's bale_dolby_uniform_type for a direct play. Declaring every Dolby track as E-AC-3 keeps picks between
/// different Dolby tracks feed switches, but Media Foundation opens an E-AC-3 track about a second later than an AC-3
/// one (it tries a spatial audio renderer first). A file whose Dolby tracks all share one AC-3 format feeds its
/// switches anyway, so it keeps AC-3 and opens at once (docs/playback/audio-switch.md).
/// </summary>
public static class PlaybackDolbyUniformType
{
    /// <summary>Each track keeps its own type.</summary>
    public const int Own = 0;

    /// <summary>Every Dolby track as E-AC-3 at the file's largest Dolby channel count.</summary>
    public const int Eac3 = 2;

    /// <param name="tracks">The file's audio tracks from the catalog; null or incomplete keeps <see cref="Eac3"/>.</param>
    public static int For(IEnumerable<(string? Codec, long? Channels)>? tracks)
    {
        long? ac3Channels = null;
        foreach (var (codec, channels) in tracks ?? [])
        {
            if (string.IsNullOrEmpty(codec) || string.Equals(codec, "eac3", StringComparison.OrdinalIgnoreCase)) return Eac3;
            if (!string.Equals(codec, "ac3", StringComparison.OrdinalIgnoreCase)) continue;
            if (channels is not > 0 || ac3Channels is { } known && known != channels) return Eac3;
            ac3Channels = channels;
        }
        return ac3Channels is null ? Eac3 : Own;
    }
}
