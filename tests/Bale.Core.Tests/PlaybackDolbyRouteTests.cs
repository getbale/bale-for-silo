using Bale.Core.Playback;

namespace Bale.Core.Tests;

public sealed class PlaybackDolbyRouteTests
{
    [Theory]
    [InlineData(0, DolbyDecoderRoute.FFmpeg)]
    [InlineData(1, DolbyDecoderRoute.System)]
    [InlineData(2, DolbyDecoderRoute.SystemForAtmos)]
    [InlineData(3, DolbyDecoderRoute.System)]
    [InlineData(-1, DolbyDecoderRoute.System)]
    [InlineData(null, DolbyDecoderRoute.System)]
    public void ChoosesTheDecoderPolicyFromTheEndpointAnswer(int? output, DolbyDecoderRoute expected) =>
        Assert.Equal(expected, PlaybackDolbyRoute.Choose(output));

    [Fact]
    public void RouteValuesMatchTheWrapper()
    {
        Assert.Equal(0, (int)DolbyDecoderRoute.FFmpeg);
        Assert.Equal(1, (int)DolbyDecoderRoute.System);
        Assert.Equal(2, (int)DolbyDecoderRoute.SystemForAtmos);
    }
}
