using Bale.Core.Api.Models;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

public class PlaybackOptionsInfoTests
{
    [Fact]
    public void FactsUseNamesPeopleKnowAndPreferTheRecipe()
    {
        var direct = new PlaybackPlan
        {
            Delivery = "original_http",
            Source = new PlaybackSource { VideoCodec = "hevc", AudioCodec = "eac3", AudioChannels = 6, Height = 2160, DynamicRange = "hdr10" },
        };
        Assert.Equal("4K · Direct play · HEVC · Dolby Digital Plus · 5.1 · English subtitles", PlaybackOptionsInfo.Facts(direct, null, "English"));

        var transcode = new PlaybackPlan
        {
            Delivery = "server_transcode_hls",
            Source = direct.Source,
            EffectiveRecipe = new EffectiveRecipeV3 { VideoCodec = "h264", AudioCodec = "aac", AudioChannels = 2, Height = 1080 },
        };
        Assert.Equal("1080p · Transcode · H.264 · Dolby Digital Plus · 5.1 → AAC · Stereo", PlaybackOptionsInfo.Facts(transcode, null, null));
    }

    [Fact]
    public void AudioComesFromThePlayingTrackWhenThePlanLeavesItOut()
    {
        var plan = new PlaybackPlan { Delivery = "original_http", Source = new PlaybackSource { VideoCodec = "h264" } };
        Assert.Equal("Direct play · H.264", PlaybackOptionsInfo.Facts(plan, null, null));
        var commentary = new AudioTrack { Codec = "aac", Channels = 2 };
        Assert.Equal("Direct play · H.264 · AAC · Stereo", PlaybackOptionsInfo.Facts(plan, null, null, commentary));

        var remux = new PlaybackPlan
        {
            Delivery = "server_remux_hls",
            Source = new PlaybackSource { VideoCodec = "hevc" },
            EffectiveRecipe = new EffectiveRecipeV3 { AudioCodec = "eac3", AudioChannels = 6 },
        };
        var truehd = new AudioTrack { Codec = "truehd", Channels = 8 };
        Assert.Equal("Remux · HEVC · Dolby TrueHD · 7.1 → Dolby Digital Plus · 5.1", PlaybackOptionsInfo.Facts(remux, null, null, truehd));
        var direct = new PlaybackPlan
        {
            Delivery = "original_http",
            Source = new PlaybackSource { VideoCodec = "hevc", AudioCodec = "aac", AudioChannels = 2 },
            EffectiveRecipe = new EffectiveRecipeV3 { AudioCodec = "aac", AudioChannels = 2 },
        };
        Assert.Equal("Direct play · HEVC · Dolby Digital · Stereo", PlaybackOptionsInfo.Facts(direct, null, null,
            new AudioTrack { Codec = "ac3", Channels = 2 }));
        var eac3 = new AudioTrack { Codec = "eac3", Channels = 6 };
        Assert.Equal("Remux · HEVC · Dolby Digital Plus · 5.1", PlaybackOptionsInfo.Facts(remux, null, null, eac3));
    }

    [Theory]
    [InlineData("avc1.640029", "H.264")]
    [InlineData("video/hevc", "HEVC")]
    [InlineData("dvhe.08.06", "Dolby Vision")]
    [InlineData("av01.0.08M.10", "AV1")]
    [InlineData("vc1", "VC-1")]
    [InlineData(null, null)]
    public void VideoCodecShortNames(string? codec, string? expected) => Assert.Equal(expected, PlaybackOptionsInfo.VideoCodecName(codec));
}
