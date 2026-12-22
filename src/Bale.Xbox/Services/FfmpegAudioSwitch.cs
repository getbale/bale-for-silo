using System.Runtime.InteropServices;
using FFmpegInteropX;

namespace Bale.Xbox.Services;

/// <summary>
/// The wrapper's in-place audio switch (2.1.0-bale.100, release default on direct plays of the original): with
/// <see cref="InPlaceKey"/> set, a mid-play pick of a track in the same format as the playing one is fed into the audio
/// stream Media Foundation already plays (no MF stream switch, no pipeline restart). A different codec, channel layout
/// or bit depth answers "not possible" and the caller does the normal Media Foundation switch.
/// </summary>
internal static class FfmpegAudioSwitch
{
    /// <summary>The FFmpeg option that enables the feed switch (set at open; ffmpeg-tune switchinplace=off leaves it unset).</summary>
    internal const string InPlaceKey = "bale_audio_switch_in_place";

    /// <summary>Selects the wrapper's Dolby decoder policy for the file.</summary>
    internal const string DolbySystemDecoderKey = "bale_system_decoder_dolby";

    /// <summary>Matches the Windows decoder's loudness when the wrapper decodes Dolby in FFmpeg.</summary>
    internal const string DolbyLevelMatchKey = "bale_dolby_level_match";

    /// <summary>Wrapper bale.103 key, release value 3 (bale.141) with the feed: every Dolby track is declared at the file's
    /// largest Dolby channel count, as E-AC-3 when the file has an E-AC-3 track and as AC-3 otherwise, so Dolby picks stay
    /// feed switches (owner, 2026-12-09). Media Foundation opens E-AC-3 about a second later than AC-3.</summary>
    internal const string DolbyUniformTypeKey = "bale_dolby_uniform_type";
    internal const int ReleaseDolbyUniformType = 3;

    /// <summary>Wrapper bale.104 key, release value 1 with the feed: decoded audio (TrueHD, DTS, FLAC, PCM) is output as
    /// float 48 kHz 7.1, so decoded picks stay feed switches (owner, 2026-12-09).</summary>
    internal const string PcmUniformTypeKey = "bale_pcm_uniform_type";

    /// <summary>Wrapper bale.108 key, release value 1 on every FFmpeg open: TrueHD is decoded by bale_gpu's own decoder
    /// (bale_truehd) instead of FFmpeg's (owner, 2026-12-09).</summary>
    internal const string TrueHdDecoderKey = "bale_truehd_decoder";

    /// <summary>Wrapper bale.110 key, release value 1 on every FFmpeg open: FLAC is decoded by bale_gpu's own decoder
    /// (bale_flac, patched claxon) instead of FFmpeg's (owner, 2026-12-09).</summary>
    internal const string FlacDecoderKey = "bale_flac_decoder";

    /// <summary>Wrapper bale.111 key, opt-in (debug ffmpeg-tune swr=on): decoded audio is converted (format, channels,
    /// rate) by bale_gpu's bale_swr (rubato) instead of swresample.</summary>
    internal const string SwrConverterKey = "bale_swr";

    /// <summary>Wrapper bale.112 key, opt-in (debug ffmpeg-tune opus=on): Opus is decoded by bale_gpu's own decoder
    /// (bale_opus, opus-pure) instead of FFmpeg's.</summary>
    internal const string OpusDecoderKey = "bale_opus_decoder";

    /// <summary>Wrapper bale.113 key, opt-in (debug ffmpeg-tune vorbis=on): Vorbis is decoded by bale_gpu's own decoder
    /// (bale_vorbis, lewton) instead of FFmpeg's.</summary>
    internal const string VorbisDecoderKey = "bale_vorbis_decoder";

    /// <summary>Wrapper bale.118 key, opt-in (debug ffmpeg-tune dvdsub=on): DVD subtitles (SPU/VobSub) are decoded by
    /// bale_gpu's own decoder (bale_sub_dvd) instead of FFmpeg's.</summary>
    internal const string DvdSubDecoderKey = "bale_sub_dvd_decoder";

    /// <summary>Wrapper bale.124 key, opt-in (debug ffmpeg-tune dvbsub=on): DVB subtitles are decoded by bale_gpu's own
    /// decoder (bale_sub_dvb) instead of FFmpeg's, in sink mode.</summary>
    internal const string DvbSubDecoderKey = "bale_sub_dvb_decoder";

    /// <summary>Wrapper bale.117 key, opt-in (debug ffmpeg-tune alac=on): ALAC is decoded by bale_gpu's own decoder
    /// (bale_alac, alac) instead of FFmpeg's.</summary>
    internal const string AlacDecoderKey = "bale_alac_decoder";

    /// <summary>Wrapper bale.121 key, opt-in (debug ffmpeg-tune mp2=on): MPEG audio Layer I/II is decoded by bale_gpu's own
    /// decoder (bale_mpa, nanomp3-core) instead of FFmpeg's.</summary>
    internal const string Mp2DecoderKey = "bale_mp2_decoder";

    /// <summary>Wrapper bale.122 key, opt-in (debug ffmpeg-tune pcm=on): PCM, Blu-ray LPCM and DVD LPCM are decoded by
    /// bale_gpu's own decoder (bale_pcm) instead of FFmpeg's.</summary>
    internal const string PcmDecoderKey = "bale_pcm_decoder";

    // A plain C export outside FFmpegMediaSource's WinRT API; takes the source's default interface. It takes the source's
    // mutex and stops the packet reader synchronously, so callers run it off the UI thread.
    // Feed the audio stream Media Foundation already plays from the track with this container audio ordinal.
    // 0 = switched, 1 = not possible (formats differ, key off), -1 = error.
    [DllImport("FFmpegInteropX.dll", ExactSpelling = true)]
    private static extern int bale_audio_switch_feed(IntPtr source, int ordinal);

    /// <summary>
    /// True when the wrapper now feeds that track; false means the caller does the normal MF switch. Blocks on the
    /// wrapper's lock: never call it on the UI thread.
    /// </summary>
    internal static bool Feed(FFmpegMediaSource source, int ordinal)
    {
        try
        {
            var result = bale_audio_switch_feed(((WinRT.IWinRTObject)source).NativeObject.ThisPtr, ordinal);
            Log.Info($"player: audio feed switch ordinal={ordinal} result={result}{(result == 0 ? "" : " (normal Media Foundation switch)")}");
            return result == 0;
        }
        catch (Exception ex) when (ex is EntryPointNotFoundException or DllNotFoundException)
        {
            Log.Info("player: wrapper has no bale_audio_switch_feed (needs 2.1.0-bale.99)");
            return false;
        }
    }
}
