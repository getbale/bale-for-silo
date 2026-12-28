using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <summary>
/// The largest picture that each of the console's hardware decoders accepts, asked once per process
/// (native/bale-native/src/console/decoders.rs).
/// </summary>
internal static class HardwareDecodeProbe
{
    /// <summary>Null means the probe failed or found nothing, and the claims fall back to the fixed 1080p baseline.</summary>
    internal static Task<HardwareDecodeLimits?> Limits => Task.Run(() =>
    {
        ConsoleFacts.Wait(rav1g: false);
        return ConsoleFacts.Read("decoders", ConsoleAnswer.Decoders);
    });
}
