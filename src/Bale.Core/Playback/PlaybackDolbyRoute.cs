namespace Bale.Core.Playback;

/// <summary>The wrapper's bale_system_decoder_dolby values.</summary>
public enum DolbyDecoderRoute
{
    FFmpeg = 0,
    System = 1,
    SystemForAtmos = 2,
}

public static class PlaybackDolbyRoute
{
    /// <summary>
    /// FFmpeg decodes all Dolby on a plain output, where Atmos objects would only be mixed down. The system decoder keeps
    /// Atmos files on an output with a spatial format, and all Dolby when the output takes a bitstream or is unknown.
    /// </summary>
    /// <param name="output">bale_gpu_dolby_output's answer; null before the first one.</param>
    public static DolbyDecoderRoute Choose(int? output) => output switch
    {
        0 => DolbyDecoderRoute.FFmpeg,
        2 => DolbyDecoderRoute.SystemForAtmos,
        _ => DolbyDecoderRoute.System,
    };
}
