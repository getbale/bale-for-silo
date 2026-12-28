using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <summary>What a start tells the server of this console (native/bale-native/src/console/claims.rs). Debug overrides stay in PlayerPage.</summary>
internal static class PlaybackClaims
{
    /// <summary>
    /// The connected display's HDR and what this console decodes. On the UI thread, which goes on when the decoders and rav1g.dll have
    /// been looked at. <c>Rav1g</c>: the claims have rav1g's AV1 entry.
    /// </summary>
    /// <param name="rav1g">
    /// The attempt may claim rav1g's AV1 entry: up to 2160p60 at the 40 Mbps soft ceiling, beside dav1d's 1080p60, and the HDR AV1 tone
    /// map of rav1g's display pass. It applies only where rav1g.dll is usable and software video is measured; debug av1-decoder dav1d /
    /// av1-claim 1080 pass false.
    /// </param>
    /// <param name="hardwareOnlyAbove1080p">The viewer's setting Hardware Decoding is 4K Only.</param>
    internal static async Task<(DeviceCapabilities Capabilities, bool SoftwareVideo, bool Rav1g)> DetectAsync(bool rav1g = true, bool hardwareOnlyAbove1080p = false)
    {
        if (!ConsoleFacts.IsKnown(rav1g)) await Task.Run(() => ConsoleFacts.Wait(rav1g));
        var claims = ConsoleFacts.Read(ConsoleAnswer.ClaimsQuestion(rav1g, hardwareOnlyAbove1080p), ConsoleAnswer.Claims)!;
        return (claims.Capabilities, claims.SoftwareVideo, claims.Rav1g);
    }
}
