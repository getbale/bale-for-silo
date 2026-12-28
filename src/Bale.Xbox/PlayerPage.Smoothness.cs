#if DEBUG_SERVER
using System.Globalization;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

public sealed partial class PlayerPage
{
    private static void LogSmoothnessSummary(PlaybackSmoothnessSnapshot smoothness, DebugDecoderSnapshot decoder, double? fps)
    {
        Log.Info($"player: smoothness summary Missed frames: {smoothness.MissedText}; Stalls: {smoothness.StallsText}; "
            + $"Dropped (engine): {smoothness.DroppedFrames.ToString(CultureInfo.InvariantCulture)}; "
            + $"Decode rate: {decoder.DecodeRateText(fps)}; Decoder discarded: {decoder.DiscardedText}; "
            + $"Starved: {decoder.StarvedText}; Playback time: {smoothness.PlaybackTimeText}");
    }
}
#endif
