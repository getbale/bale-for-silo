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
