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
    /// <summary>Keep the system decoder when the endpoint accepts Dolby or its capability is unknown.</summary>
    public static DolbyDecoderRoute Choose(int? bitstreamOutput) =>
        bitstreamOutput == 0 ? DolbyDecoderRoute.SystemForAtmos : DolbyDecoderRoute.System;
}
