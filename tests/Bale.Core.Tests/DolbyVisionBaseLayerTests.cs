using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>Dolby Vision profile 8 base-layer fallback (silo-server client_dv8_base_layer_fallback_v1).</summary>
public class DolbyVisionBaseLayerTests
{
    [Fact]
    public void TheConsoleClaimsTheBaseLayerOnTheOriginalDeliveryOnly()
    {
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto,
            ConsoleEvidence.Default with { ProgressiveSupported = true }, PlaybackTestSupport.Identity);
        Assert.Contains(PlaybackProtocol.ClientDolbyVision8BaseLayerClaim, start.ClientPlaybackContext.Deliveries["original_http"].ValidatedClaims);
        Assert.DoesNotContain(PlaybackProtocol.ClientDolbyVision8BaseLayerClaim, start.ClientPlaybackContext.Deliveries["progressive"].ValidatedClaims);
        Assert.DoesNotContain(PlaybackProtocol.ClientDolbyVision8BaseLayerClaim, start.ClientPlaybackContext.Deliveries["hls"].ValidatedClaims);
        // The claim never promises Dolby Vision output: no DV profiles are claimed.
        Assert.Empty(start.ClientPlaybackContext.Deliveries["original_http"].HdrDetails.DolbyVisionProfiles);
    }
}
