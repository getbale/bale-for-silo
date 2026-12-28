namespace Bale.Core.Playback;

/// <summary>How one mount plays: which decoder and which of the console's stages. Decided by native/bale-core/src/route.rs.</summary>
/// <param name="SoftwareFallback">
/// A hardware codec (H.264/HEVC/VP9) inside a software envelope the attempt claims, selected when hardware cannot take it
/// or by the device-local hardware-decoder preference: FFmpeg
/// decodes it, through the console stage where one applies (docs/software-decode.md phases A and B; then
/// <see cref="ConsoleStage"/> with <see cref="SoftwareVideo"/>). Any other software route of a hardware codec is refused
/// (film_opening), and the failure replan withdraws the codec.
/// </param>
public sealed record PlaybackRouteDecision(bool UseFfmpeg, bool SoftwareVideo, string? VideoCodec, string? AudioCodec, long? AudioOrdinal,
    long? VideoWidth, long? VideoHeight, bool DolbyVisionBaseLayer = false, bool ConsoleToneMap = false,
    bool DolbyVision7BaseLayer = false, bool ConsoleDownscale = false, bool SoftwareFallback = false, bool SoftwarePreferred = false)
{
    public bool SoftwareAudio => UseFfmpeg && SoftwareDecodePolicy.AudioCodecs.Contains(AudioCodec!);
    /// <summary>The console's bale_gpu stage runs: the HDR tone map, or the SDR scale-only downscale.</summary>
    public bool ConsoleStage => ConsoleToneMap || ConsoleDownscale;
}
