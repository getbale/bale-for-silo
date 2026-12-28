using Bale.Core.Playback;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public class SoftwareVideoSupportTests
{
    [Fact]
    public void WithoutSoftwareVideoDropsAv1AndMpeg4ButKeepsHardwareVideoAndAudioFallbacks()
    {
        var device = SoftwareDecodePolicy.WithoutSoftwareVideo(ConsoleEvidence.Default);
        Assert.Equal(new[] { "h264", "hevc" }, device.VideoCodecs);
        Assert.Equal(new[] { "h264", "hevc" }, device.VideoDecode.Select(decode => decode.Codec));
        Assert.All(device.VideoDecode, decode => Assert.True(decode.Hardware));
        Assert.Equal(ConsoleEvidence.Default.AudioDecodeCodecs, device.AudioDecodeCodecs);
        Assert.Contains("av1", ConsoleEvidence.Default.VideoCodecs); // The shared default is untouched.
    }

    [Fact]
    public void AStartWithoutSoftwareVideoMentionsAv1NowhereAndDropsTheSoftwareDecodeFeature()
    {
        var device = SoftwareDecodePolicy.WithoutSoftwareVideo(ConsoleEvidence.Default);
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt-id", null, PlaybackSelection.Auto, device,
            PlaybackTestSupport.Identity);
        Assert.DoesNotContain("av1", start.ClientCapabilities.CodecsVideo);
        Assert.DoesNotContain(start.ClientCapabilities.VideoDecode, decode => decode.Codec == "av1");
        Assert.All(start.ClientPlaybackContext.Deliveries.Values, delivery => Assert.DoesNotContain("av1", delivery.VideoCodecs));
        Assert.DoesNotContain(PlaybackProtocol.SoftwareVideoDecodeFeature, start.ClientFeatures);
    }
}
