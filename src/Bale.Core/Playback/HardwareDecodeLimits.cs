namespace Bale.Core.Playback;

/// <summary>A picture size a hardware decoder accepts.</summary>
public readonly record struct DecodeSize(int Width, int Height);

/// <summary>
/// What the console's own hardware video decoders report: the largest picture each decoder
/// profile accepts, null when the profile is missing. Plain data, so the claims built from it
/// can be tested off the console.
/// </summary>
public sealed record HardwareDecodeLimits(DecodeSize? H264 = null, DecodeSize? HevcMain = null,
    DecodeSize? HevcMain10 = null, DecodeSize? Vp9Profile0 = null, DecodeSize? Vp9Profile2 = null,
    DecodeSize? Vc1 = null, DecodeSize? Mpeg2 = null)
{
    /// <summary>
    /// The probe walk failed part-way (one profile or the rest of the walk). Its measured profiles are
    /// kept; H.264/HEVC that it did not measure fall back to the fixed 1080p baseline instead of being
    /// treated as absent (ConsoleEvidence.BuildVideoDecode).
    /// </summary>
    public bool Partial { get; init; }
}
