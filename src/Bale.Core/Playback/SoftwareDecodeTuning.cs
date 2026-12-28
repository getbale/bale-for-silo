namespace Bale.Core.Playback;

/// <summary>Software-video defaults for the debug probes; a film has them from native/bale-core/src/film_opening/settings.rs.</summary>
public sealed record SoftwareDecodeTuning(int? DecodeAheadFrames = null, int? Dav1dMaxFrameDelay = null)
{
    // Above 1080p each decoded P010 frame is ~25 MB. The 4K console A/B measured 8 frames with half the buffer at ~460 MiB
    // less than 16 with 1 s, with zero late frames and the same post-seek refill speed.
    public const int DefaultDecodeAheadFrames = 16;
    public const int Above1080pDecodeAheadFrames = 8;
    // Zero-copy retune (input-idle console A/B, Brawl and Shrek 4K): dav1d frame delay 6 holds ~190-200
    // MiB less than 8 with the same CPU and stalls; 5 and 4 save more but stall noticeably more in heavy
    // scenes. Trimming decode-ahead or BufferTime further also added stalls.
    public const int Above1080pDav1dMaxFrameDelay = 6;
    // Owner, 2026-11-27: the dav1d path applies grain on the GPU only (fork mode 3: D3D11 staged upload + bale_gpu grain;
    // CPU grain only when the fork's open-time probe fails). Fork modes: 0 = dav1d applies grain (debug grain=dav1d),
    // 2 = the fork's zero-copy GPU grain (Bale no longer requests it), 3 = GPU grain on D3D11. Export-only bale_dav1d_export_film_grain=1
    // overrides every mode for grain=off.
    public const int FilmGrainMode = 3;

    public static SoftwareDecodeTuning ForVideo(bool softwareVideo, long? width = null, long? height = null) =>
        !softwareVideo ? new()
        : Above1080p(width, height) ? new(Above1080pDecodeAheadFrames, Above1080pDav1dMaxFrameDelay)
        : new(DefaultDecodeAheadFrames, null);

    /// <summary>Unknown dimensions count as not above 1080p, keeping the measured 1080p defaults.</summary>
    public static bool Above1080p(long? width, long? height) => width is > 1920 || height is > 1080;
}
