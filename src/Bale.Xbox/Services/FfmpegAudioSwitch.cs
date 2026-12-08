#if DEBUG_SERVER
using System.Runtime.InteropServices;
using FFmpegInteropX;

namespace Bale.Xbox.Services;

/// <summary>
/// Wrapper 2.1.0-bale.97's opt-in in-place audio switch (bale_audio_switch_in_place=1, ffmpeg-tune switchinplace=on):
/// the app announces an audio-to-audio switch right before it selects the new stream, so for up to 5 s the wrapper
/// answers Media Foundation's Startings without a reader seek. Debug-only while the fork's design is tested.
/// </summary>
internal static class FfmpegAudioSwitch
{
    // A plain C export outside FFmpegMediaSource's WinRT API; takes the source's default interface.
    // Returns 0 when noted, -1 when the pointer is not an FFmpegMediaSource.
    [DllImport("FFmpegInteropX.dll", ExactSpelling = true)]
    private static extern int bale_audio_switch_next(IntPtr source);

    internal static void Announce(FFmpegMediaSource source)
    {
        try
        {
            var result = bale_audio_switch_next(((WinRT.IWinRTObject)source).NativeObject.ThisPtr);
            Log.Info($"player: audio switch announced to the wrapper result={result}");
        }
        catch (Exception ex) when (ex is EntryPointNotFoundException or DllNotFoundException)
        {
            Log.Info("player: wrapper has no bale_audio_switch_next (needs 2.1.0-bale.97)");
        }
    }
}
#endif
