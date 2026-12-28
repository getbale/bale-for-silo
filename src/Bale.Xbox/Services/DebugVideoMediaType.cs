#if DEBUG_SERVER
using System.Globalization;
using Bale.Core.Native;
using FFmpegInteropX;

namespace Bale.Xbox.Services;

/// <summary>
/// The picture's format as the film's item names it (track) and as its source describes it with the first sample (mss), in words for
/// the statistics and the log. Rust reads both (native/bale-native/src/film/media_type.rs).
/// </summary>
/// <param name="route">"ffmpeg", or whose reader plays the film.</param>
internal sealed class DebugVideoMediaType(string route)
{
    internal string? Track { get; private set; }
    internal string? Sample { get; private set; }

    /// <summary>The film has opened: its track is known, and doesn't change.</summary>
    internal void Opened(FilmFigures? figures)
    {
        Track = figures?.TrackFormat is { } track ? Describe(route, "track", track)
            : $"route={route} source=track unavailable (no selected video track)";
        Log.Info("player: video media type " + Track);
    }

    /// <param name="hasStarted">A decoder may have been given up since the film opened. Before, that isn't known.</param>
    internal void Refresh(FilmFigures figures, bool hasStarted)
    {
        if (figures.SampleFormat is not { } format) return;
        var isFirst = Sample is null;
        var description = Describe("ffmpeg", "mss", format) + Decoder(figures, hasStarted);
        if (description != Sample) Log.Info("player: video media type " + description);
        Sample = description;
        // Every attribute the system decoder is handed.
        if (isFirst) Log.Info("player: video media type attrs route=ffmpeg source=mss " + DebugMediaAttributes.Describe(format.Values()));
    }

    internal static string Describe(string route, string source, FilmFormat format)
    {
        // A subtype should be a short MF name/FourCC or GUID. Never echo arbitrary media text.
        var subtype = format.Subtype;
        if (string.IsNullOrEmpty(subtype)) subtype = "unset";
        else if (Guid.TryParse(subtype, out var id))
        {
            // Windows SDK mfapi.h: FFmpegInteropX also supplies the P010 GUID as a string.
            subtype = id == new Guid("30313050-0000-0010-8000-00aa00389b71") ? "P010"
                : id == new Guid("3231564e-0000-0010-8000-00aa00389b71") ? "NV12" : id.ToString("D");
        }
        else if (subtype.Length > 80 || !subtype.All(c => char.IsAsciiLetterOrDigit(c) || c is '_' or '-')) subtype = "unknown";
        return string.Create(CultureInfo.InvariantCulture,
            $"route={route} source={source} subtype={subtype} width={format.Width} height={format.Height} ")
            + DebugVideoColour.Describe(format.Values());
    }

    private static string Decoder(FilmFigures figures, bool hasStarted)
    {
        var engine = (DecoderEngine?)figures.Video?.Engine;
        var hardware = (HardwareDecoderStatus?)figures.Video?.Hardware;
        var description = $" decoderMode={figures.DecoderMode}" + engine switch
        {
            // FFmpegInteropX's SystemDecoder uses compressed sample providers; FFmpeg engines
            // expose decoded pixels (NV12/P010 etc.). Report the actual engine, never infer from mode.
            DecoderEngine.SystemDecoder => " decoder=system compressed=yes",
            DecoderEngine.FFmpegSoftwareDecoder => " decoder=ffmpeg-software compressed=no",
            DecoderEngine.FFmpegD3D11HardwareDecoder => " decoder=ffmpeg-d3d11 compressed=no",
            _ => " decoder=unknown compressed=unknown",
        } + $" hardwareStatus={hardware?.ToString() ?? "unknown"}"
            + (hasStarted ? " decoderStatus=observed" : " decoderStatus=pending");
        // The status can remain Available after a D3D11 provider falls back. The live engine is authoritative; never
        // describe software as d3d11va.
        return hasStarted && figures.DecoderMode == nameof(VideoDecoderMode.Automatic) && engine == DecoderEngine.FFmpegSoftwareDecoder
            ? description + " fallback=software" : description;
    }
}
#endif
