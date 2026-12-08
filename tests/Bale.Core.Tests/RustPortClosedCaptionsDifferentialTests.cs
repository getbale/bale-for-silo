using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class RustPortClosedCaptionsDifferentialTests
{
    [Fact]
    public void StaticChannelAndTapsHelpersMatchReference()
    {
        for (uint ch = 0; ch <= 10; ch++)
        {
            Assert.Equal(PlaybackClosedCaptionsReference.IsChannel(ch), PlaybackClosedCaptions.IsChannel(ch));
            if (PlaybackClosedCaptionsReference.IsChannel(ch))
                Assert.Equal(PlaybackClosedCaptionsReference.TrackIndexOf(ch), PlaybackClosedCaptions.TrackIndexOf(ch));
            else
                Assert.Throws<ArgumentOutOfRangeException>(() => PlaybackClosedCaptions.TrackIndexOf(ch));
        }

        for (var idx = -10; idx <= 5; idx++)
            Assert.Equal(PlaybackClosedCaptionsReference.ChannelOf(idx), PlaybackClosedCaptions.ChannelOf(idx));

        string[] codecs = ["", "h264", "hevc", "mpeg2video", "vp9", "av1", "H264", "mpeg4"];
        foreach (var codec in codecs)
        {
            foreach (var useFfmpeg in new[] { false, true })
            {
                var route = new PlaybackRouteDecision(useFfmpeg, false, codec, "aac", 0, 1920, 1080);
                Assert.Equal(PlaybackClosedCaptionsReference.Taps(route), PlaybackClosedCaptions.Taps(route));
            }
        }
    }

    [Fact]
    public void StateMachineMatchesReferenceOnRandomSequences()
    {
        var rng = new Random(0x5EED_1701);
        PlaybackPlan?[] plans =
        [
            null,
            new PlaybackPlan(),
            new PlaybackPlan { SelectedTracks = new SelectedTracksV3 { Subtitle = new TrackIdentityV3 { Id = "sub-1" } } },
            new PlaybackPlan { SelectedTracks = new SelectedTracksV3 { Subtitle = new TrackIdentityV3 { Index = 0 } } },
            new PlaybackPlan { SelectedTracks = new SelectedTracksV3 { Subtitle = new TrackIdentityV3 { Index = -1 } } },
        ];
        PlaybackSelectorOption[] baseOptions =
        [
            new("Off", string.Empty, true, TrackIndex: -1),
            new("English", "SRT", false, TrackIndex: 0),
        ];

        for (var trial = 0; trial < 200; trial++)
        {
            var expected = new PlaybackClosedCaptionsReference();
            var actual = new PlaybackClosedCaptions();

            for (var step = 0; step < 50; step++)
            {
                var op = rng.Next(6);
                switch (op)
                {
                    case 0:
                        var seen = (uint)rng.Next(0, 0x400);
                        Assert.Equal(expected.Observe(seen), actual.Observe(seen));
                        break;
                    case 1:
                        var ch = (uint)rng.Next(0, 6);
                        var plan = plans[rng.Next(plans.Length)];
                        if (PlaybackClosedCaptionsReference.IsChannel(ch))
                            Assert.Equal(expected.Pick(ch, plan), actual.Pick(ch, plan));
                        else
                            Assert.Throws<ArgumentOutOfRangeException>(() => actual.Pick(ch, plan));
                        break;
                    case 2:
                        var track = rng.Next(-6, 4);
                        if (PlaybackClosedCaptionsReference.ChannelOf(track) is not null)
                            Assert.Throws<ArgumentOutOfRangeException>(() => actual.PickTrack(track));
                        else
                            Assert.Equal(expected.PickTrack(track), actual.PickTrack(track));
                        break;
                    case 3:
                        var p = plans[rng.Next(plans.Length)];
                        Assert.Equal(expected.PlanPlays(p), actual.PlanPlays(p));
                        break;
                    case 4:
                        Assert.Equal(expected.WithEntries(baseOptions), actual.WithEntries(baseOptions));
                        break;
                    default:
                        for (uint c = 0; c <= 5; c++)
                        {
                            Assert.Equal(expected.Offers(c), actual.Offers(c));
                            Assert.Equal(expected.TitleOf(c), actual.TitleOf(c));
                        }
                        break;
                }

                Assert.Equal(expected.Channel, actual.Channel);
                Assert.Equal(expected.Found, actual.Found);
                Assert.Equal(expected.Discovered, actual.Discovered);
                Assert.Equal(expected.AllFound, actual.AllFound);
                Assert.Equal(expected.Selected, actual.Selected);
                Assert.Equal(expected.Offered, actual.Offered);
            }
        }
    }
}
