using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// What C# asks about the closed captions (docs/closed-captions.md). Their rows in the player's lists are Rust's
/// (native/bale-app/src/player_face/tests/shelf.rs), and so is what is found, what a pick does and what a remount keeps
/// (native/bale-core/src/player_subtitles/tests/captions.rs); how the player page uses it is PlayerClosedCaptionsWiringTests.
/// </summary>
public class PlaybackClosedCaptionsTests
{
    [Fact]
    public void EachChannelHasItsOwnTrackIndexThatNoServerTrackUses()
    {
        // -1 is Off and 0 and up are the server's combined subtitle indexes: the CC rows take -2 to -5.
        Assert.Equal([-2, -3, -4, -5], new uint[] { 1, 2, 3, 4 }.Select(PlaybackClosedCaptions.TrackIndexOf));
        Assert.Throws<ArgumentOutOfRangeException>(() => PlaybackClosedCaptions.TrackIndexOf(0));
        Assert.Throws<ArgumentOutOfRangeException>(() => PlaybackClosedCaptions.TrackIndexOf(5));
    }

    /// <summary>The route names the codecs as the decoder of captions knows them (playback_closed_captions.rs <c>taps</c>).</summary>
    [Theory]
    [InlineData("avc", "h264")]
    [InlineData("h265", "hevc")]
    public void TheRouteNamesTheCodecsThatCaptionsAreReadFrom(string planned, string expected) =>
        Assert.Equal(expected, PlaybackRoutePolicy.Decide(PlaybackRoutePolicyTests.Plan("original_http", planned, "aac"), false).VideoCodec);
}
