#if DEBUG_SERVER
namespace Bale.Core.Native;

/// <summary>A film's streams and who decodes them (film/figures.rs).</summary>
/// <param name="Packets">What the library that hands over the packets says of itself, if it reads the film.</param>
/// <param name="Verdict">The last one on rav1g's pictures.</param>
/// <param name="GpuEngine">Whether those came from the graphics processor.</param>
public sealed record FilmFigures(FilmVideoFigures? Video, FilmAudioFigures? Audio, string? Packets, string? Verdict, bool? GpuEngine)
{
    // What FFmpegInteropX was set to, and the picture's format as its source describes it with the first sample and as the
    // item's track.
    public string? ReadAhead { get; init; }
    public string? StreamReads { get; init; }
    public string? HdrSupport { get; init; }
    public string? DecoderMode { get; init; }
    public FilmFormat? SampleFormat { get; init; }
    public FilmFormat? TrackFormat { get; init; }
}

/// <param name="Decoder">For people, like the audio's.</param>
/// <param name="Engine">FFmpegInteropX's number for it, and <paramref name="Hardware"/> its number for what the console has.</param>
public sealed record FilmVideoFigures(string Codec, string Decoder, int Engine, int Hardware, int Width, int Height, double FramesPerSecond);

public sealed record FilmAudioFigures(string Codec, string Decoder, int Channels);

/// <summary>A format in Media Foundation's terms (film/media_type.rs).</summary>
/// <param name="Properties">Pairs of a name and an object with one value, whose name is its type.</param>
public sealed record FilmFormat(string Subtype, uint Width, uint Height, System.Text.Json.JsonElement[][] Properties)
{
    /// <summary>The properties as Windows' own classes give them.</summary>
    public Dictionary<Guid, object> Values()
    {
        var values = new Dictionary<Guid, object>();
        foreach (var pair in Properties)
            foreach (var value in pair[1].EnumerateObject())
                values[pair[0].GetGuid()] = value.Name switch
                {
                    "uint32" => value.Value.GetUInt32(),
                    "uint64" => ulong.Parse(value.Value.GetString()!, System.Globalization.CultureInfo.InvariantCulture),
                    "double" => value.Value.GetDouble(),
                    "guid" => value.Value.GetGuid(),
                    "blob" => Convert.FromHexString(value.Value.GetString()!),
                    "text" => value.Value.GetString()!,
                    // A type without a name here.
                    _ => value.Value.GetInt32(),
                };
        return values;
    }
}
#endif
